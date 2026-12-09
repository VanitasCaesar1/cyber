//! The hippo desktop app (`docs/designs/desktop.md`): a window over hippo's files, built on
//! Rune. The binary is `main.rs`; everything else is here so tests can build the same view
//! headless that the window draws.

pub mod check;
pub mod shell;
pub mod tokens;
pub mod ui;

use rune::{App, AppSpec, Cx, El, Titlebar};

use crate::shell::Section;

/// The window's state. One value; every screen reads it.
#[derive(Clone, Debug)]
pub struct State {
    pub section: Section,
    pub auto_keep: bool,
}

impl Default for State {
    fn default() -> Self {
        State {
            section: Section::Home,
            auto_keep: true,
        }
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
        scenes: &[
            ("home", |s| s.section = Section::Home),
            ("memory", |s| s.section = Section::Memory),
            ("activity", |s| s.section = Section::Activity),
            ("settings", |s| s.section = Section::Settings),
            ("auto-keep-off", |s| s.auto_keep = false),
        ],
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
