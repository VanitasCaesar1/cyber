//! The window's frame (`docs/designs/app-console.md`, The frame): a full-width top bar, a rail
//! down the left edge under it, and the chosen section filling the rest on the canvas.
//!
//! The top bar is the window's drag area, 48 points tall, with the traffic lights in its left
//! end, then the mark and the name, the four sections as tabs, and the hooks reading. The rail
//! holds the window's tools: Search, the Needs-you bell and Read again. Both are bracketed, with
//! the brackets inside because they sit flush with the window's edge.

use rune::{Color, Cx, El, Tx, col, el, row, text};

use crate::State;
use crate::data::{Hooks, Tone};
use crate::home::Tab;
use crate::tokens::{Tokens, space};
use crate::ui::console::{self, Bracket, Item, TabStyle};
use crate::ui::ty;

/// The top bar's height, with the traffic lights centred in it.
pub const TOP_BAR: f32 = 48.0;
/// Where the mark starts: the traffic lights' inset, at least.
pub const TRAFFIC_LIGHTS: f32 = 78.0;

/// The four sections, in the tabs' order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Home,
    Memory,
    Loadout,
    Settings,
}

impl Section {
    pub const ALL: [Section; 4] = [
        Section::Home,
        Section::Memory,
        Section::Loadout,
        Section::Settings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Section::Home => "Home",
            Section::Memory => "Memory",
            Section::Loadout => "Loadout",
            Section::Settings => "Settings",
        }
    }

    pub fn index(self) -> usize {
        Section::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }
}

/// The window's tree: the top bar over the rail and the section, on the canvas.
pub fn window(s: &State, cx: &mut Cx<State>) -> El {
    let t = Tokens::for_appearance(cx.system_dark());
    let kit = t.kit();
    let insets = cx.chrome_insets();
    // Reduce Motion, for the handlers that move the map; and a focused button inside a sideways
    // row scrolls its card into view.
    s.home_view.reduce_motion.set(cx.is_reduced_motion());
    cx.tab_into_view();
    let body = match s.section {
        Section::Home => crate::home::screen(&t, s),
        Section::Loadout => crate::loadout_view::screen(&t, s),
        Section::Settings => crate::settings_view::screen(&t, s),
        other => placeholder(&t, other),
    };
    let mut layer = Vec::new();
    crate::sheet::build(&t, &kit, s, &mut layer);
    crate::loadout_sheet::build(&t, &kit, s, &mut layer);
    let needs = s.data.as_ref().map_or(0, |d| d.needs.len());
    let window = col()
        .key("window")
        .w_full()
        .h_full()
        .fill(t.canvas)
        .child(top_bar(
            &t,
            s.section,
            insets.leading,
            s.data.as_ref().map(|d| d.hooks),
        ))
        .child(
            row()
                .key("below")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(rail(&t, needs, s.loader.is_pending()))
                // The section fills the rest, flush against the top bar and the rail. Home draws
                // its own margins around its panels; until a section is restyled it keeps the
                // margin the old grid had.
                .child(
                    el().key("body")
                        .grow(1.0)
                        .min_w(0.0)
                        .h_full()
                        .padding(if s.section == Section::Home {
                            0.0
                        } else {
                            space::MARGIN
                        })
                        .child(body),
                ),
        );
    rune_kit::root(window, layer)
}

/// The hooks reading as the top bar draws it: its words, its dot and what it says in full.
///
/// The words and dot are Home's hooks chip as it was: "HOOKS 4 AGENTS" in ok, "HOOKS 3 OF 4" in
/// warn or bad, "HOOKS: NO AGENT FOUND" with a faint dot when none is found. A warn or bad tone
/// adds a word ("· CHECK", "· PROBLEM"), so the tone is never colour alone. `full` is the
/// tooltip and the accessible name, which give the reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    pub words: String,
    pub full: String,
    pub tone: Option<Tone>,
}

impl Reading {
    pub fn of(hooks: &Hooks) -> Reading {
        let agents = |n: usize| format!("{n} agent{}", if n == 1 { "" } else { "s" });
        match (hooks.found, hooks.tone) {
            (0, _) => Reading {
                words: "Hooks: no agent found".to_owned(),
                full: "Hooks: no agent found. Cyber looks for the agents it supports in their usual folders.".to_owned(),
                tone: None,
            },
            (_, Tone::Ok) => Reading {
                words: format!("Hooks {}", agents(hooks.with_hook)),
                full: format!(
                    "Hooks: every agent found has its hook, {}.",
                    agents(hooks.with_hook)
                ),
                tone: Some(Tone::Ok),
            },
            (_, Tone::Warn) => Reading {
                words: format!("Hooks {} of {} · Check", hooks.with_hook, hooks.found),
                full: format!(
                    "Hooks: {} of {} agents found have their hook. Check which in Settings, Agents.",
                    hooks.with_hook, hooks.found
                ),
                tone: Some(Tone::Warn),
            },
            (_, Tone::Bad) => Reading {
                words: format!("Hooks {} of {} · Problem", hooks.with_hook, hooks.found),
                full: format!(
                    "Hooks: {} of {} agents found have their hook, and sessions are starting without memory. See Settings, Agents.",
                    hooks.with_hook, hooks.found
                ),
                tone: Some(Tone::Bad),
            },
        }
    }

    /// The dot's colour.
    pub fn dot(&self, t: &Tokens) -> Color {
        match self.tone {
            None => t.faint,
            Some(Tone::Ok) => t.ok,
            Some(Tone::Warn) => t.warn,
            Some(Tone::Bad) => t.bad,
        }
    }
}

fn top_bar(t: &Tokens, section: Section, inset: f32, hooks: Option<Hooks>) -> El {
    let items: Vec<Item> = Section::ALL
        .iter()
        .map(|s| {
            Item::new(
                format!("top-bar/tab/{}", s.label().to_lowercase()),
                s.label(),
            )
        })
        .collect();
    let tabs = console::tab_list(
        t,
        "top-bar/tabs",
        "Sections",
        &items,
        section.index(),
        TabStyle::Bar { height: TOP_BAR },
        |s: &mut State, i: usize| s.go(Section::ALL[i]),
    );
    let mut bar = row()
        .key("top-bar")
        .w_full()
        .h(TOP_BAR)
        .center_y()
        .fill(t.frame)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.edge)
        .window_drag()
        // The mark follows the traffic lights at today's offset: 20 points after the larger of
        // the leading inset and 78.
        .child(el().w(inset.max(TRAFFIC_LIGHTS) + space::MARGIN))
        .child(
            row()
                .key("name")
                .gap(8.0)
                .center_y()
                .child(console::cyber_mark(t, 16.0))
                .child(text("CYBER").font(ty::TITLE).color(t.text).a11y_hidden())
                .role("heading")
                .level(1)
                .label("Cyber"),
        )
        .child(el().grow(1.0))
        .child(tabs)
        .child(el().grow(1.0));
    if let Some(h) = hooks {
        let reading = Reading::of(&h);
        // The reading is a pill that opens Home on its HOOKS tab, with focus on the first card's
        // button.
        let reading = console::pill(t, reading.words.as_str(), Some(reading.dot(t)))
            .key("top-bar/hooks")
            .role("button")
            .label(reading.full.clone())
            .help(reading.full)
            .hit()
            .hover_fill(t.raised)
            .press_border(t.text)
            .on_press(|s: &mut State, tx: &mut Tx| s.open_home(Tab::Hooks, tx));
        bar = bar.child(console::focusable(reading, t));
    }
    bar.child(el().w(20.0))
        .child(console::brackets(t, Bracket::Inside))
}

/// The rail: Search, the Needs-you bell and, at the foot, Read again, which shows its pressed
/// state while a read runs (`busy`). The window's tools, not its sections.
fn rail(t: &Tokens, needs: usize, busy: bool) -> El {
    col()
        .key("rail")
        .w(space::RAIL)
        .h_full()
        // Clear of the brackets, which sit 4 points in and reach 14 points along each edge.
        .py(20.0)
        .gap(8.0)
        .items_center()
        .fill(t.frame)
        .border_sides([0.0, 1.0, 0.0, 0.0], t.edge)
        .child(
            console::rail_button(
                t,
                "search",
                "Search",
                "Search ⌘K",
                console::search_glyph(t),
                0,
                false,
            )
            .on_press(|s: &mut State| s.toggle_search()),
        )
        .child(
            console::rail_button(
                t,
                "bell",
                "Needs you",
                "Needs you",
                console::bell_glyph(t),
                needs,
                false,
            )
            // Home on NEEDS YOU, with focus on the first card's button.
            .on_press(|s: &mut State, tx: &mut Tx| s.open_home(Tab::NeedsYou, tx)),
        )
        .child(el().grow(1.0))
        .child(
            console::rail_button(
                t,
                "reload",
                "Read again",
                "Read again ⌘R",
                console::refresh_glyph(t),
                0,
                busy,
            )
            .on_press(|s: &mut State| s.reload()),
        )
        .child(console::brackets(t, Bracket::Inside))
}

/// A section that is not built yet.
fn placeholder(t: &Tokens, section: Section) -> El {
    console::panel(t)
        .key(format!("placeholder/{}", section.label().to_lowercase()))
        .w_full()
        .h_full()
        .center()
        .child(
            text(format!("{} is not built yet", section.label()))
                .font(ty::LEAD)
                .color(t.muted),
        )
}
