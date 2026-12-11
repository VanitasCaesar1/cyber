use cyber_core::usage::local_offset_at;
use rune::{Cx, El, Tx, col, el, row, text};
use time::OffsetDateTime;

use crate::State;
use crate::data::{Hooks, Tone};
use crate::home::Tab;
use crate::tokens::{Tokens, space};
use crate::ui::console::{self, Item, TabStyle};
use crate::ui::ty;

pub const TOP_BAR: f32 = 48.0;
pub const TRAFFIC_LIGHTS: f32 = 78.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Home,
    Memory,
    Loadout,
    Settings,
}

impl Section {
    pub const ALL: [Section; 3] = [Section::Home, Section::Loadout, Section::Settings];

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

pub fn window(s: &State, cx: &mut Cx<State>) -> El {
    let t = Tokens::for_appearance(s.appearance.dark(cx.system_dark()));
    let insets = cx.chrome_insets();
    s.home_view.reduce_motion.set(cx.is_reduced_motion());
    crate::ui::button::set_reduced_motion(cx.is_reduced_motion());
    cx.tab_into_view();
    let body = match s.section {
        _ if s.parts => crate::parts::screen(&t, s),
        Section::Home => crate::home::screen(&t, s),
        Section::Loadout => crate::loadout_view::screen(&t, s),
        Section::Settings => crate::settings_view::screen(&t, s),
        other => placeholder(&t, other),
    };
    let mut layer = Vec::new();
    crate::sheet::build(&t, s, &mut layer);
    crate::actions::build(&t, s, &mut layer);
    crate::loadout_sheet::build(&t, s, &mut layer);
    layer.extend(crate::ui::toast::layer(
        &t,
        s,
        crate::ui::toast::bottom_inset(s.section == Section::Home)
            + if s.section == Section::Loadout {
                crate::loadout_view::toast_lift(s)
            } else {
                0.0
            },
    ));
    let needs = s.overview().map_or(0, |d| d.needs().len());
    let window = col()
        .key("window")
        .w_full()
        .h_full()
        .fill(t.canvas)
        .child(top_bar(
            &t,
            s.section,
            insets.leading,
            s.overview().map(|d| d.hooks),
            Read {
                at: s.read_at,
                reading: s.asked_read && s.loader.is_pending(),
            },
            if s.section == Section::Home && !s.parts {
                s.next_step_in_top_bar()
            } else {
                None
            },
        ))
        .child(
            row()
                .key("below")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(rail(&t, needs))
                .child(
                    el().key("body")
                        .grow(1.0)
                        .min_w(0.0)
                        .h_full()
                        .padding(if s.section == Section::Home {
                            0.0
                        } else {
                            space::PAGE
                        })
                        .child(body),
                ),
        );
    rune_kit::root(window, layer)
}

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
            (_, Tone::Warn) if hooks.with_hook == hooks.found => Reading {
                words: format!("Hooks · {} to set up", hooks.missing),
                full: format!(
                    "Hooks: {}. Set up hooks adds it.",
                    crate::data::missing_hooks(hooks.missing)
                ),
                tone: Some(Tone::Warn),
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

    pub fn dot(&self, t: &Tokens) -> El {
        crate::ui::state::dot_of(t, self.tone)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Read {
    pub at: Option<OffsetDateTime>,
    pub reading: bool,
}

pub fn local_now() -> OffsetDateTime {
    let now = OffsetDateTime::now_utc();
    now.to_offset(local_offset_at(now))
}

impl Read {
    pub fn words(&self) -> Option<String> {
        if self.reading {
            return Some("Reading".to_owned());
        }
        self.at
            .map(|t| format!("Read {:02}:{:02}", t.hour(), t.minute()))
    }
}

fn top_bar(
    t: &Tokens,
    section: Section,
    inset: f32,
    hooks: Option<Hooks>,
    read: Read,
    next: Option<crate::ui::error::Action>,
) -> El {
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
        .child(el().w(inset.max(TRAFFIC_LIGHTS) + space::PAGE))
        .child(
            row()
                .key("name")
                .gap(space::S)
                .center_y()
                .child(console::cyber_mark(t, 16.0))
                .child(text("CYBER").font(ty::TITLE).color(t.text).a11y_hidden())
                .role("heading")
                .level(1)
                .label("Cyber"),
        )
        .child(el().grow(1.0))
        .child(
            row()
                .key("top-bar/centre")
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .center()
                .child(tabs),
        );
    if let Some(action) = next {
        bar = bar
            .child(crate::ui::error::primary_action_button(
                t,
                "top-bar/next",
                &action,
            ))
            .child(el().w(space::S));
    }
    if let Some(h) = hooks {
        let reading = Reading::of(&h);
        let reading = console::pill_with(t, reading.words.as_str(), Some(reading.dot(t)))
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
    if let Some(words) = read.words() {
        let name = if read.reading {
            "Reading the home".to_owned()
        } else {
            format!("{words}. Read again")
        };
        bar = bar.child(
            crate::ui::button::Button::new(
                t,
                "top-bar/read",
                words,
                crate::ui::button::Tier::Quiet,
            )
            .compact()
            .enabled(!read.reading)
            .build()
            .label(name)
            .help("Read again ⌘R")
            .on_press(|s: &mut State| s.reload()),
        );
    }
    bar.child(el().w(space::M))
}

fn rail(t: &Tokens, needs: usize) -> El {
    col()
        .key("rail")
        .w(space::RAIL)
        .h_full()
        .py(space::PAGE)
        .gap(space::S)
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
            )
            .on_press(|s: &mut State, tx: &mut Tx| s.open_home(Tab::NeedsYou, tx)),
        )
}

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
