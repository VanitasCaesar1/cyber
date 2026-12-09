//! The hippo desktop app (`docs/designs/desktop.md`): a window over hippo's files, built on
//! Rune. The binary is `main.rs`; everything else is here so tests can build the same view
//! headless that the window draws.

pub mod data;
pub mod home;
pub mod shell;
pub mod tokens;
pub mod ui;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use hippo_core::hooks::AgentDirs;
use rune::{App, AppSpec, Cx, El, Latest, Titlebar, Tx, Waker};
use time::OffsetDateTime;

use crate::data::HomeData;
use crate::shell::Section;

/// How often the window wakes to check for work: a landed read, a button's "Copied" running
/// out, the skeleton's delay. Nothing draws unless one of them changed.
const TICK: Duration = Duration::from_millis(250);
/// The home is read again this often (the design's file events come later).
const RELOAD_EVERY_TICKS: u32 = 80;

/// The window's state. One value; every screen reads it.
pub struct State {
    pub section: Section,
    /// What Home shows; none until the first read lands, and the last one while the next is read.
    pub data: Option<HomeData>,
    /// Reads of the home, latest wins.
    pub loader: Latest<HomeData>,
    /// The home the app reads: `$HIPPO_HOME`, else `~/.hippo`.
    pub home: PathBuf,
    /// Where the agents keep their files: the process's environment, or a test's own.
    pub dirs: AgentDirs,
    /// The copy button last pressed and when.
    pub copied: Option<(String, Instant)>,
    /// Reads are held back: the headless "loading" scene shows the skeleton and stays there.
    pub paused: bool,
    /// The first read is taking longer than the delay, so skeletons show.
    pub skeleton: bool,
    pub ticks: u32,
}

impl Default for State {
    fn default() -> Self {
        State {
            section: Section::Home,
            data: None,
            loader: Latest::default(),
            home: data::home(),
            dirs: AgentDirs::from_env(),
            copied: None,
            paused: false,
            skeleton: false,
            ticks: 0,
        }
    }
}

impl State {
    /// Starts a read of the home in the background, unless one is still running. The loader
    /// keeps only the newest request's answer, so asking again while a read runs would throw
    /// the running read's answer away: with a read slower than the interval, Home would never
    /// get one. A slow read is let finish, and the next starts after it lands.
    pub fn reload(&self) {
        if self.paused || self.loader.is_pending() {
            return;
        }
        let (home, dirs) = (self.home.clone(), self.dirs.clone());
        self.read_with(move || data::load(&home, &dirs, OffsetDateTime::now_utc()));
    }

    /// Runs `read` in the background as the read of the home.
    fn read_with(&self, read: impl FnOnce() -> HomeData + Send + 'static) {
        self.loader.request((), move |()| read());
    }

    /// Reads the home now, on this thread: for the headless scenes, which have no time to wait.
    pub fn load_now(&mut self) {
        self.data = Some(data::load(
            &self.home,
            &self.dirs,
            OffsetDateTime::now_utc(),
        ));
    }

    fn start(&mut self, waker: Waker) {
        self.loader.set_waker(waker.clone());
        self.reload();
        let _ = std::thread::Builder::new()
            .name("hippo-tick".to_owned())
            .spawn(move || {
                loop {
                    std::thread::sleep(TICK);
                    waker();
                }
            });
    }

    /// One wake: take a landed read, expire "Copied", read again now and then. Whether
    /// anything changed, so an idle window draws nothing.
    fn tick(&mut self, tx: &mut Tx) -> bool {
        let mut changed = false;
        self.ticks = self.ticks.wrapping_add(1);
        if let Some(d) = self.loader.take() {
            self.data = Some(d);
            self.skeleton = false;
            changed = true;
        }
        if self.data.is_none() && !self.skeleton {
            self.skeleton = true;
            changed = true;
        }
        if self
            .copied
            .as_ref()
            .is_some_and(|(_, at)| at.elapsed().as_secs_f64() >= home::COPIED_FOR)
        {
            self.copied = None;
            changed = true;
        }
        if self.ticks.is_multiple_of(RELOAD_EVERY_TICKS) {
            self.reload();
        }
        if changed {
            tx.instant();
        }
        changed
    }
}

/// The window's content: the top bar over the chosen section.
pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    shell::window(s, cx)
}

/// The fonts that ship inside the app: Geist for the interface and Geist Mono for ids,
/// commands and paths (both under the SIL Open Font License; `fonts/OFL.txt`).
pub const FONTS: &[&[u8]] = &[
    include_bytes!("../fonts/Geist-Regular.ttf"),
    include_bytes!("../fonts/Geist-Medium.ttf"),
    include_bytes!("../fonts/Geist-SemiBold.ttf"),
    include_bytes!("../fonts/GeistMono-Regular.ttf"),
    include_bytes!("../fonts/GeistMono-Medium.ttf"),
];

/// The names of the two families in [`FONTS`].
pub const FAMILIES: (&str, &str) = ("Geist", "Geist Mono");

/// The spec the window and the headless tools both run.
pub fn spec() -> AppSpec<State> {
    AppSpec {
        min_size: Some(tokens::space::WINDOW_MIN),
        fonts: FONTS,
        families: FAMILIES,
        // The headless scenes read the home named by `HIPPO_HOME` before they draw, so a render
        // shows what the window would (a scratch home, never the real one, in CI and in checks).
        scenes: &[
            ("home", |s| {
                s.section = Section::Home;
                s.load_now();
            }),
            ("loading", |s| {
                s.section = Section::Home;
                s.paused = true;
                s.skeleton = true;
            }),
            ("memory", |s| {
                s.section = Section::Memory;
                s.load_now();
            }),
            ("activity", |s| {
                s.section = Section::Activity;
                s.load_now();
            }),
            ("settings", |s| {
                s.section = Section::Settings;
                s.load_now();
            }),
        ],
        setup: Some(|s: &mut State, waker| s.start(waker)),
        poll: Some(|s: &mut State, _, tx: &mut Tx| s.tick(tx)),
        ..AppSpec::new("hippo", tokens::space::WINDOW, State::default, view)
    }
}

/// Opens the window, or runs a headless tool when Rune's flags (`--snap`, `--tree`,
/// `--scene`, `--theme`) are on the command line.
pub fn run() {
    rune::set_app_id("dev.hippo.app");
    App::new(spec())
        .titlebar(Titlebar::new(shell::TOP_BAR))
        .run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn slow_read() -> HomeData {
        std::thread::sleep(Duration::from_millis(300));
        let mut d = data::load(
            std::path::Path::new("/nonexistent-hippo-home"),
            &AgentDirs::default(),
            OffsetDateTime::now_utc(),
        );
        d.dream_at = "slow".to_owned();
        d
    }

    /// The loader keeps only the newest request's answer, so a reload that started a new read
    /// while a slow one ran would throw the slow one's answer away, again and again: a read
    /// slower than the interval would never land. It lands instead.
    #[test]
    fn a_read_slower_than_the_interval_still_lands() {
        let s = State {
            home: "/nonexistent-hippo-home".into(),
            dirs: AgentDirs::default(),
            ..State::default()
        };
        s.read_with(slow_read);
        assert!(s.loader.is_pending());
        // The interval comes round three times while it runs.
        for _ in 0..3 {
            s.reload();
        }
        let until = Instant::now() + Duration::from_secs(5);
        let landed = loop {
            if let Some(d) = s.loader.take() {
                break d;
            }
            assert!(Instant::now() < until, "the slow read never landed");
            std::thread::sleep(Duration::from_millis(20));
        };
        assert_eq!(landed.dream_at, "slow", "the answer is the running read's");
        // Once it has landed the next reload starts a read again.
        s.reload();
        assert!(s.loader.is_pending());
    }
}
