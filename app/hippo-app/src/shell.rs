//! The window: a top bar (name, section capsule, search and bell) over the chosen section.
//!
//! The bar is a custom row in the window's title area (desktop.md, Information
//! architecture): the traffic lights and the name on the left, a capsule of four sections
//! in the middle, two round buttons on the right.

use rune::{Cx, El, col, el, row, text};
use rune_kit::SegmentedControl;

use crate::State;
use crate::tokens::{Tokens, space};
use crate::ui::{glass, ty};

/// The top bar's height, with the traffic lights centred in it.
pub const TOP_BAR: f32 = 56.0;

/// The four sections, in the capsule's order.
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

/// The window's tree: canvas, top bar, then the section.
pub fn window(s: &State, cx: &mut Cx<State>) -> El {
    let t = Tokens::for_appearance(cx.system_dark());
    let kit = t.kit();
    let insets = cx.chrome_insets();
    let body = match s.section {
        Section::Home => crate::home::screen(&t, s),
        Section::Loadout => crate::loadout_view::screen(&t, s),
        Section::Settings => crate::settings_view::screen(&t, s),
        other => placeholder(&t, other),
    };
    let mut layer = Vec::new();
    crate::sheet::build(&t, &kit, s, &mut layer);
    crate::loadout_sheet::build(&t, &kit, s, &mut layer);
    let window = col()
        .key("window")
        .w_full()
        .h_full()
        .fill(t.canvas)
        .child(canvas_pools(&t))
        .child(top_bar(
            &t,
            &kit,
            s.section,
            insets.leading,
            s.data.as_ref().is_some_and(|d| d.needs_you()),
        ))
        .child(
            el().key("body")
                .w_full()
                .grow(1.0)
                .px(space::MARGIN)
                .pb(space::MARGIN)
                .child(body),
        );
    rune_kit::root(window, layer)
}

/// The canvas is graphite lifted in two soft pools, top left and bottom right.
fn canvas_pools(t: &Tokens) -> El {
    let pool = |x: f32, y: f32, key: &str| {
        el().key(key.to_string())
            .absolute(x, y)
            .size(900.0, 900.0)
            .radial_gradient(
                [0.5, 0.5],
                450.0,
                [(0.0, t.canvas_pool), (1.0, t.canvas_pool.alpha(0.0))],
            )
    };
    el().key("pools")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .child(pool(-420.0, -480.0, "pool-top"))
        .child(pool(700.0, 300.0, "pool-bottom"))
}

fn top_bar(t: &Tokens, kit: &rune_kit::Kit, section: Section, inset: f32, needs_you: bool) -> El {
    let labels: Vec<&str> = Section::ALL.iter().map(|s| s.label()).collect();
    let capsule = SegmentedControl::new(&labels, Some(section.index()))
        .label("Sections")
        .fit()
        .on_pick(|s: &mut State, i: usize, _| s.section = Section::ALL[i])
        .build(kit);
    row()
        .key("top-bar")
        .w_full()
        .h(TOP_BAR)
        .px(space::MARGIN)
        .center_y()
        .window_drag()
        .child(el().w(inset.max(78.0)))
        .child(text("Cyber").font(ty::LEAD).color(t.text).key("name"))
        .child(el().grow(1.0))
        .child(capsule)
        .child(el().grow(1.0))
        .child(
            row()
                .key("top-bar/buttons")
                .gap(8.0)
                .child(
                    glass::round_button(t, "search", "Search", glass::search_glyph(t), false)
                        .on_press(|s: &mut State| s.search.open = true),
                )
                .child(glass::round_button(
                    t,
                    "bell",
                    "Needs you",
                    glass::bell_glyph(t),
                    needs_you,
                )),
        )
}

/// A section that is not built yet.
fn placeholder(t: &Tokens, section: Section) -> El {
    glass::tile(t)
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
