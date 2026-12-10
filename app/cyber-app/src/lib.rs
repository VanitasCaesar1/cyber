//! The cyber desktop app (`docs/designs/desktop.md`): a window over cyber's files, built on
//! Rune. The binary is `main.rs`; everything else is here so tests can build the same view
//! headless that the window draws.

pub mod data;
pub mod home;
pub mod instincts;
pub mod instincts_view;
pub mod loadout;
pub mod loadout_edit;
pub mod loadout_sheet;
pub mod loadout_view;
pub mod search;
pub mod settings;
pub mod settings_view;
pub mod sheet;
pub mod shell;
pub mod skill_edit;
pub mod tokens;
pub mod ui;
pub mod words;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use cyber_core::hooks::AgentDirs;
use rune::{App, AppSpec, Cx, El, Key, KeyEvent, Latest, TextEdit, Titlebar, Tx, Waker};
use time::OffsetDateTime;

use crate::data::HomeData;
use crate::shell::Section;

/// How often the window wakes to check for work: a landed read, a button's "Copied" running
/// out, the skeleton's delay. Nothing draws unless one of them changed.
const TICK: Duration = Duration::from_millis(250);
/// The home is read again this often (the design's file events come later).
const RELOAD_EVERY_TICKS: u32 = 80;
/// The home's size is measured at most this often, and only while Settings' Advanced pane
/// shows it: the walk looks at every file in the home.
const SIZE_EVERY: Duration = Duration::from_secs(60);

/// Whether the home's size should be measured now: the pane that shows it is open, no walk
/// is running, and the last one is a minute old or there is none.
fn size_due(shown: bool, running: bool, last: Option<Instant>, now: Instant) -> bool {
    shown && !running && last.is_none_or(|at| now.duration_since(at) >= SIZE_EVERY)
}

/// The search sheet's state: whether it is open, the field, the latest results and the row
/// the arrow keys are on.
pub struct SearchState {
    pub open: bool,
    pub query: TextEdit,
    pub results: search::Results,
    /// Reads of the home for a query; the latest wins, after a short pause in typing.
    pub loader: Latest<search::Results>,
    pub selected: usize,
}

impl Default for SearchState {
    fn default() -> Self {
        SearchState {
            open: false,
            query: TextEdit::default(),
            results: search::Results::default(),
            loader: Latest::default().debounce(Duration::from_millis(60)),
            selected: 0,
        }
    }
}

/// The window's state. One value; every screen reads it.
pub struct State {
    pub section: Section,
    /// What Home shows; none until the first read lands, and the last one while the next is read.
    pub data: Option<HomeData>,
    /// Reads of the home, latest wins.
    pub loader: Latest<HomeData>,
    /// The home the app reads: `$CYBER_HOME`, else `~/.cyber`.
    pub home: PathBuf,
    /// Where the agents keep their files: the process's environment, or a test's own.
    pub dirs: AgentDirs,
    pub search: SearchState,
    /// The Settings section on show.
    pub pane: settings_view::Pane,
    /// The chip on show in the Loadout, by name; none shows the first.
    pub chip: Option<String>,
    /// Something the Loadout tried and could not do, such as opening the editor.
    pub loadout_problem: Option<String>,
    /// The Loadout's open editors, one per chip the person has looked at or started.
    pub editors: Vec<loadout_edit::Editor>,
    /// The name being typed for a new chip.
    pub new_chip: Option<loadout_edit::NewChip>,
    /// The confirmation sheet for a save or an undo of a chip.
    pub confirm: Option<loadout_edit::Confirm>,
    /// Toasts after a change, newest last.
    pub toasts: Vec<loadout_edit::Toast>,
    pub toast_id: u64,
    /// Whether a person can confirm a write here, read when the app starts.
    pub person: loadout_edit::Person,
    /// Something Settings tried and could not do, such as opening the editor.
    pub problem: Option<String>,
    /// Where to look for `claude`: this machine's, or a test's own.
    pub lookup: cyber_core::skills::Lookup,
    /// What the last look for `claude` found; none until it has run.
    pub claude: Option<skill_edit::Found>,
    /// The look for `claude`, run in the background while the Instincts page is open.
    pub check_loader: Latest<cyber_core::skills::Check>,
    /// Something the skills part tried and could not do, such as a plan that refused.
    pub skill_problem: Option<String>,
    /// The home's size and when it was measured: none until measured, and `None` inside when
    /// the home held more files than the walk looks at.
    pub size: Option<(Instant, Option<u64>)>,
    /// The walk that measures it.
    pub size_loader: Latest<Option<u64>>,
    /// The copy button last pressed and when.
    pub copied: Option<(String, Instant)>,
    /// Reads are held back: the headless "loading" scene shows the skeleton and stays there.
    pub paused: bool,
    /// The first read is taking longer than the delay, so skeletons show.
    pub skeleton: bool,
    pub ticks: u32,
    /// Home's tab, and the map's placement, selection and camera.
    pub home_view: home::HomeView,
}

impl Default for State {
    fn default() -> Self {
        State {
            section: Section::Home,
            data: None,
            loader: Latest::default(),
            home: data::home(),
            dirs: AgentDirs::from_env(),
            search: SearchState::default(),
            pane: settings_view::Pane::default(),
            chip: None,
            loadout_problem: None,
            editors: Vec::new(),
            new_chip: None,
            confirm: None,
            toasts: Vec::new(),
            toast_id: 0,
            person: loadout_edit::Person::from_env(),
            problem: None,
            lookup: cyber_core::skills::Lookup::system(),
            claude: None,
            check_loader: Latest::default(),
            skill_problem: None,
            size: None,
            size_loader: Latest::default(),
            copied: None,
            paused: false,
            skeleton: false,
            ticks: 0,
            home_view: home::HomeView::default(),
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

    /// Takes a landed size, and starts a new walk when one is due. Whether anything changed.
    pub fn measure_size(&mut self) -> bool {
        let mut changed = false;
        if let Some(n) = self.size_loader.take() {
            self.size = Some((Instant::now(), n));
            changed = true;
        }
        let shown = self.section == Section::Settings && self.pane == settings_view::Pane::Advanced;
        let running = self.size_loader.is_pending();
        if !self.paused && size_due(shown, running, self.size.map(|s| s.0), Instant::now()) {
            let home = self.home.clone();
            self.size_loader
                .request(home, |home| settings::dir_size(&home));
        }
        changed
    }

    /// Reads the home now, on this thread: for the headless scenes, which have no time to wait.
    pub fn load_now(&mut self) {
        self.data = Some(data::load(
            &self.home,
            &self.dirs,
            OffsetDateTime::now_utc(),
        ));
        self.size = Some((Instant::now(), settings::dir_size(&self.home)));
        self.sync_editors();
        self.sync_map();
    }

    /// Searches for what the field holds, in the background.
    pub fn ask(&mut self) {
        let query = self.search.query.text.trim().to_owned();
        if query.is_empty() {
            // Nothing to find: clear at once, and drop any search still on its way.
            self.search.loader.cancel();
            self.search.results = search::Results::default();
            self.search.selected = 0;
            return;
        }
        let home = self.home.clone();
        self.search
            .loader
            .request((query, home), |(q, home)| search::search(&home, &q));
    }

    /// Does what ↵ does on a row: copies a command, or opens a note in the editor.
    pub fn activate(&mut self, tx: &mut Tx, key: &str, action: &search::Action) {
        match action {
            search::Action::Copy(text) => {
                tx.copy(text.clone());
                self.copied = Some((format!("search/copy/{text}"), Instant::now()));
            }
            search::Action::Open(path) => {
                if let Err(e) = rune::open_path(path) {
                    self.search.results.problem = Some(format!("Can't open {key}: {e}"));
                }
            }
        }
    }

    /// ↵ in the field: the row the arrow keys are on, or the first.
    pub fn activate_selected(&mut self, tx: &mut Tx) {
        let found = {
            let rows = self.search.results.rows();
            rows.get(self.search.selected)
                .or(rows.first())
                .map(|i| (i.key.clone(), i.action.clone()))
        };
        if let Some((key, action)) = found {
            self.activate(tx, &key, &action);
        }
    }

    /// Searches on this thread: for the headless scenes, which have no time to wait.
    pub fn ask_now(&mut self, query: &str) {
        self.search.query.text = query.to_owned();
        self.search.results = search::search(&self.home, query);
        self.search.selected = 0;
    }

    /// Opens or closes the sheet, keeping what was typed.
    pub fn toggle_search(&mut self) {
        self.search.open = !self.search.open;
    }

    /// Shows `section`. Opening Home from another section clears its tab, so it opens on NEEDS
    /// YOU if anything needs the person and on THIS WEEK otherwise.
    pub fn go(&mut self, section: Section) {
        if section != self.section {
            if section == Section::Home {
                self.home_view.tab = None;
                self.home_view.coverage_open = false;
            }
            self.section = section;
        }
    }

    /// A key the focused control left alone: ⌘K, ⌘R, ⌘1 to ⌘4 and ⌘, anywhere; the arrows in the sheet.
    fn key(&mut self, ev: &KeyEvent) -> bool {
        if ev.is_command('k') {
            self.toggle_search();
            return true;
        }
        // ⌘R reads the home now, as the rail's Read again does.
        if ev.is_command('r') {
            self.reload();
            return true;
        }
        for (i, section) in Section::ALL.iter().enumerate() {
            if ev.is_command(char::from(b'1' + i as u8)) {
                self.go(*section);
                self.search.open = false;
                return true;
            }
        }
        if ev.is_command(',') {
            self.go(Section::Settings);
            self.search.open = false;
            return true;
        }
        if self.section == Section::Home && !self.search.open && self.home_key(ev) {
            return true;
        }
        if self.section == Section::Loadout && !self.search.open && self.confirm.is_none() {
            // ⌘S opens the save sheet; N starts a new chip from the board.
            if ev.is_command('s') {
                self.open_save_sheet();
                return true;
            }
            if let Key::Text(t) = &ev.key
                && (t == "n" || t == "N")
                && !ev.mods.cmd
                && self.new_chip.is_none()
            {
                self.start_new_chip();
                return true;
            }
        }
        self.arrows(ev)
    }

    /// ↑ and ↓ in the sheet move the row ↵ opens; the field passes them here before it uses them.
    pub fn arrows(&mut self, ev: &KeyEvent) -> bool {
        if !self.search.open && self.confirm.is_none() && self.section == Section::Loadout {
            return self.move_chip(ev);
        }
        if self.search.open {
            let rows = sheet::row_count(&self.search.results);
            match ev.key {
                Key::Down if rows > 0 => {
                    self.search.selected = (self.search.selected + 1).min(rows - 1);
                    return true;
                }
                Key::Up => {
                    self.search.selected = self.search.selected.saturating_sub(1);
                    return true;
                }
                _ => {}
            }
        }
        false
    }

    /// The arrows move the Loadout's chip: right and down to the next, left and up to the
    /// previous, stopping at either end.
    fn move_chip(&mut self, ev: &KeyEvent) -> bool {
        let rows = self.board();
        if rows.is_empty() {
            return false;
        }
        let at = loadout_view::selected(self, &rows);
        let to = match ev.key {
            Key::Right | Key::Down => (at + 1).min(rows.len().saturating_sub(1)),
            Key::Left | Key::Up => at.saturating_sub(1),
            _ => return false,
        };
        match rows.get(to) {
            Some(c) => {
                let name = c.name.clone();
                self.select_chip(&name);
                true
            }
            None => false,
        }
    }

    fn start(&mut self, waker: Waker) {
        self.loader.set_waker(waker.clone());
        self.search.loader.set_waker(waker.clone());
        self.size_loader.set_waker(waker.clone());
        self.check_loader.set_waker(waker.clone());
        self.reload();
        let _ = std::thread::Builder::new()
            .name("cyber-tick".to_owned())
            .spawn(move || {
                loop {
                    std::thread::sleep(TICK);
                    waker();
                }
            });
    }

    /// One wake: take a landed read, expire "Copied", read again now and then. Whether
    /// anything changed, so an idle window draws nothing.
    fn tick(&mut self, now: f64, tx: &mut Tx) -> bool {
        let mut changed = false;
        let (moved, wake) = self.advance_map(now);
        changed |= moved;
        if wake {
            // A glide draws the map frame by frame: ask for the next frame, not a poll round.
            tx.wake_after(Duration::from_millis(16));
        }
        self.ticks = self.ticks.wrapping_add(1);
        if let Some(found) = self.search.loader.take() {
            // An answer to a query the field no longer holds is stale; keep what it has.
            if found.query == self.search.query.text.trim() {
                self.search.results = found;
                self.search.selected = 0;
                changed = true;
            }
        }
        if let Some(d) = self.loader.take() {
            self.data = Some(d);
            self.sync_map();
            self.skeleton = false;
            // The editors look at their files again, so a change made elsewhere shows.
            self.sync_editors();
            changed = true;
        }
        changed |= self.expire_toasts();
        changed |= self.measure_size();
        changed |= self.check_claude();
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
        // The headless scenes read the home named by `CYBER_HOME` before they draw, so a render
        // shows what the window would (a scratch home, never the real one, in CI and in checks).
        scenes: &[
            ("home", |s| {
                s.section = Section::Home;
                s.load_now();
            }),
            // Home on each bottom tab, and at the window's least size (the script sets the size).
            ("home-needs", |s| home_tab_scene(s, home::Tab::NeedsYou)),
            ("home-week", |s| home_tab_scene(s, home::Tab::ThisWeek)),
            ("home-start", |s| home_tab_scene(s, home::Tab::StartBlock)),
            ("home-hooks", |s| home_tab_scene(s, home::Tab::Hooks)),
            ("home-small", |s| {
                s.section = Section::Home;
                s.load_now();
            }),
            // The sheet over Home, for the words in `CYBER_APP_QUERY` (default "hook").
            ("search", |s| {
                s.section = Section::Home;
                s.load_now();
                s.search.open = true;
                let q = std::env::var("CYBER_APP_QUERY").unwrap_or_else(|_| "hook".to_owned());
                s.ask_now(&q);
            }),
            ("search-empty", |s| {
                s.section = Section::Home;
                s.load_now();
                s.search.open = true;
                s.ask_now("zebra crossing");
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
            ("loadout", |s| {
                s.section = Section::Loadout;
                s.load_now();
            }),
            // The Loadout's editor and its sheets, as a person at the window sees them: the
            // scenes stand in for the person (`loadout_scene`), so Save and Undo show enabled.
            // Nothing is ever written: no scene presses a confirm button.
            ("loadout-edit", |s| {
                loadout_scene(s, "craft");
                type_into(s, "craft", "Sheets leave in 150 ms.\n");
            }),
            ("loadout-overcap", |s| {
                loadout_scene(s, "migrations");
            }),
            ("loadout-sheet-save", |s| {
                loadout_scene(s, "craft");
                type_into(s, "craft", "Sheets leave in 150 ms.\n");
                s.open_save_sheet();
            }),
            ("loadout-sheet-fit", |s| {
                loadout_scene(s, "migrations");
                cut_to_lines(s, "migrations", 60);
                s.open_save_sheet();
            }),
            ("loadout-sheet-undo", |s| {
                loadout_scene(s, "craft");
                s.open_undo_sheet("craft");
            }),
            ("loadout-sheet-undo-new", |s| {
                loadout_scene(s, "ops");
                s.open_undo_sheet("ops");
            }),
            ("loadout-toast", |s| {
                loadout_scene(s, "craft");
                s.push_toast(
                    "Saved craft".to_owned(),
                    Some("Same as `cyber chip write craft --from <file>`.".to_owned()),
                    Some("craft".to_owned()),
                );
            }),
            ("loadout-new", |s| {
                loadout_scene(s, "craft");
                s.start_new_chip();
                if let Some(n) = s.new_chip.as_mut() {
                    n.name.text = "ci".to_owned();
                }
            }),
            ("settings", |s| {
                s.section = Section::Settings;
                s.load_now();
            }),
            ("settings-agents", |s| {
                s.section = Section::Settings;
                s.pane = settings_view::Pane::Agents;
                s.load_now();
            }),
            // Instincts, chips and skills, as a person at the window sees it. The scenes look for
            // `claude` only under the scratch HOME (`instincts_scene`), and only ever open a
            // sheet: none presses a confirm button.
            ("settings-instincts", instincts_scene),
            ("settings-instincts-sheet", |s| {
                instincts_scene(s);
                s.open_skill_sheet("default", "design", true);
            }),
            ("settings-instincts-undo", |s| {
                instincts_scene(s);
                s.open_skill_undo_sheet("default");
            }),
            ("settings-advanced", |s| {
                s.section = Section::Settings;
                s.pane = settings_view::Pane::Advanced;
                s.load_now();
            }),
        ],
        setup: Some(|s: &mut State, waker| s.start(waker)),
        on_key: Some(|s: &mut State, ev: &KeyEvent, _: &mut Tx| s.key(ev)),
        poll: Some(|s: &mut State, now, tx: &mut Tx| s.tick(now, tx)),
        ..AppSpec::new("Cyber", tokens::space::WINDOW, State::default, view)
    }
}

/// Home with `tab` chosen.
fn home_tab_scene(s: &mut State, tab: home::Tab) {
    s.section = Section::Home;
    s.load_now();
    s.home_view.tab = Some(tab);
}

/// A Loadout scene: the chips folder read, `chip` on show, and a person present, since a render
/// shows the window as the person has it. The scenes only ever open a sheet; none presses
/// a confirm button.
fn loadout_scene(s: &mut State, chip: &str) {
    s.section = Section::Loadout;
    s.person = loadout_edit::Person::present();
    s.load_now();
    s.select_chip(chip);
}

/// An Instincts scene: the page open, a person present, and `claude` looked for in the scratch
/// HOME alone: no fixed install path and no login shell, so a render never runs the real one.
fn instincts_scene(s: &mut State) {
    s.section = Section::Settings;
    s.pane = settings_view::Pane::Instincts;
    s.person = loadout_edit::Person::present();
    s.lookup = cyber_core::skills::Lookup {
        user_home: s.dirs.user_home.clone(),
        fixed: Vec::new(),
        shell: None,
        timeout: Duration::from_secs(2),
    };
    s.load_now();
    s.check_claude_now();
}

/// Types `more` at the end of `chip`'s editor.
fn type_into(s: &mut State, chip: &str, more: &str) {
    if let Some(e) = s.editor_mut(chip) {
        e.edit.text.push_str(more);
    }
}

/// Cuts `chip`'s editor down to its first `n` lines.
fn cut_to_lines(s: &mut State, chip: &str, n: usize) {
    if let Some(e) = s.editor_mut(chip) {
        let kept: Vec<&str> = e.edit.text.lines().take(n).collect();
        e.edit.text = format!("{}\n", kept.join("\n"));
    }
}

/// Opens the window, or runs a headless tool when Rune's flags (`--snap`, `--tree`,
/// `--scene`, `--theme`) are on the command line.
pub fn run() {
    rune::set_app_id("dev.cyber.app");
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
            std::path::Path::new("/nonexistent-cyber-home"),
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
            home: "/nonexistent-cyber-home".into(),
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

    #[test]
    fn the_size_is_due_only_while_shown_and_a_minute_after_the_last() {
        let t0 = Instant::now();
        let later = t0 + SIZE_EVERY;
        assert!(!size_due(false, false, None, t0), "not shown");
        assert!(!size_due(true, true, None, t0), "one is running");
        assert!(size_due(true, false, None, t0), "never measured");
        assert!(!size_due(
            true,
            false,
            Some(t0),
            later - Duration::from_secs(1)
        ));
        assert!(size_due(true, false, Some(t0), later));
    }

    #[test]
    fn the_home_is_walked_only_while_the_advanced_pane_is_open_and_then_once() {
        let tmp = std::env::temp_dir();
        let mut s = State {
            home: tmp.join("cyber-app-size-test-never-written"),
            dirs: AgentDirs::default(),
            ..State::default()
        };
        // Home, and Settings on another pane: no walk.
        assert!(!s.measure_size());
        assert!(!s.size_loader.is_pending());
        s.section = Section::Settings;
        s.measure_size();
        assert!(!s.size_loader.is_pending());
        // Advanced: one walk, which lands.
        s.pane = settings_view::Pane::Advanced;
        s.measure_size();
        assert!(s.size_loader.is_pending());
        let until = Instant::now() + Duration::from_secs(5);
        while s.size.is_none() {
            assert!(Instant::now() < until, "the walk never landed");
            std::thread::sleep(Duration::from_millis(20));
            s.measure_size();
        }
        assert_eq!(
            s.size.map(|s| s.1),
            Some(Some(0)),
            "a home that is not there is empty"
        );
        // A minute has not passed: the next tick starts nothing.
        s.measure_size();
        assert!(!s.size_loader.is_pending());
    }
}
