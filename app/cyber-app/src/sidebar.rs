use rune::{
    El, HelpKey, Key, KeyEvent, PointerPress, PopupItem, PopupMenu, ScrollSpec, Tx, col, el, row,
    text,
};

use crate::State;
use crate::data::Tone;
use crate::home::Tab;
use crate::shell::{Read, Reading, Section, TOP_BAR, TRAFFIC_LIGHTS};
use crate::tokens::{Tokens, space};
use crate::ui::console;
use crate::ui::icons::{self, Icon};
use crate::ui::map::Block;
use crate::ui::state::Loadable;
use crate::ui::ty;

pub const WIDTH: f32 = 232.0;
pub const FITS_FROM: f32 = 900.0;
const ROW_H: f32 = 30.0;
const REPO_H: f32 = 28.0;
const SEARCH_H: f32 = 28.0;
const ICON: f32 = 16.0;
const HEADING_H: f32 = 24.0;
const SKELETON_ROWS: [f32; 4] = [132.0, 104.0, 148.0, 88.0];

impl State {
    pub fn sidebar_shown(&self) -> bool {
        if self.narrow.get() {
            self.sidebar_peek
        } else {
            self.sidebar
        }
    }

    pub fn sidebar_width(&self) -> f32 {
        if self.sidebar_shown() { WIDTH } else { 0.0 }
    }

    pub fn toggle_sidebar(&mut self) {
        if self.narrow.get() {
            self.sidebar_peek = !self.sidebar_peek;
            return;
        }
        self.sidebar = !self.sidebar;
        self.sidebar_peek = false;
        self.prefs.set_sidebar_hidden(!self.sidebar);
    }

    pub fn open_block(&mut self, index: usize) {
        self.go(Section::Home);
        self.search.open = false;
        self.select_block(index);
    }

    fn hover_block(&mut self, index: usize, inside: bool, tx: &mut Tx) {
        let next = if inside {
            Some(index)
        } else if self.home_view.hover == Some(index) {
            None
        } else {
            self.home_view.hover
        };
        if next == self.home_view.hover || self.section != Section::Home {
            tx.live_only();
            return;
        }
        self.home_view.hover = next;
    }
}

pub fn is_toggle(ev: &KeyEvent) -> bool {
    if !(ev.mods.cmd && ev.mods.ctrl) {
        return false;
    }
    match &ev.key {
        Key::Command(c) => matches!(c, 's' | 'S' | '\u{13}'),
        Key::Text(t) => matches!(t.as_str(), "s" | "S" | "\u{13}"),
        _ => false,
    }
}

pub fn busiest_first(blocks: &[Block]) -> Vec<&Block> {
    let mut blocks: Vec<&Block> = blocks.iter().collect();
    blocks.sort_by(|a, b| {
        b.sessions
            .cmp(&a.sessions)
            .then_with(|| a.label.to_lowercase().cmp(&b.label.to_lowercase()))
    });
    blocks
}

pub fn build(t: &Tokens, s: &State, inset: f32) -> El {
    col()
        .key("sidebar")
        .w(WIDTH)
        .h_full()
        .fill(t.frame)
        .border_sides([0.0, 1.0, 0.0, 0.0], t.edge)
        .child(masthead(t, inset))
        .child(search(t))
        .child(sections(t, s))
        .child(repositories(t, s))
        .child(foot(t, s))
}

fn masthead(t: &Tokens, inset: f32) -> El {
    row()
        .key("sidebar/top")
        .w_full()
        .h(TOP_BAR)
        .center_y()
        .window_drag()
        .child(el().w(inset.max(TRAFFIC_LIGHTS) + space::S))
        .child(
            row()
                .key("name")
                .gap(space::S)
                .center_y()
                .child(console::cyber_mark(t, 16.0))
                .child(text("Cyber").font(ty::HEADING).color(t.text).a11y_hidden())
                .role("heading")
                .level(1)
                .label("Cyber"),
        )
}

fn search(t: &Tokens) -> El {
    let field = row()
        .key("search")
        .role("button")
        .label("Search")
        .help("Search")
        .help_keys([HelpKey::cmd(), HelpKey::text("K")])
        .hit()
        .w_full()
        .h(SEARCH_H)
        .px(space::S)
        .gap(space::S)
        .center_y()
        .radius(space::CORNER)
        .continuous_corners()
        .fill(t.canvas)
        .border(1.0, t.edge)
        .hover_border(t.edge_strong)
        .press_border(t.text)
        .child(icons::icon(Icon::Search, t.muted, 14.0).a11y_hidden())
        .child(text("Search").font(ty::BODY).color(t.muted).a11y_hidden())
        .child(el().grow(1.0))
        .child(text("⌘K").font(ty::PILL).color(t.faint).a11y_hidden())
        .on_press(|s: &mut State| s.toggle_search());
    el().w_full()
        .px(space::S)
        .pb(space::M)
        .child(console::quick(console::focusable(field, t)))
}

fn section_icon(section: Section) -> Icon {
    match section {
        Section::Loadout => Icon::Loadout,
        Section::Settings => Icon::Settings,
        _ => Icon::Home,
    }
}

fn shortcut(section: Section) -> &'static str {
    match section {
        Section::Loadout => "⌘3",
        Section::Settings => "⌘,",
        _ => "⌘1",
    }
}

fn shortcut_key(section: Section) -> &'static str {
    match section {
        Section::Loadout => "3",
        Section::Settings => ",",
        _ => "1",
    }
}

fn sections(t: &Tokens, s: &State) -> El {
    let needs = s.overview().map_or(0, |d| d.needs_count());
    let mut list = col()
        .key("sidebar/sections")
        .role("tablist")
        .label("Sections")
        .focus_group()
        .w_full()
        .px(space::S)
        .pb(space::M);
    for section in Section::ALL {
        let chosen = s.section == section && !s.parts;
        let count = if section == Section::Home { needs } else { 0 };
        list = list.child(section_row(t, section, chosen, count));
    }
    list
}

fn section_row(t: &Tokens, section: Section, chosen: bool, needs: usize) -> El {
    let ink = if chosen { t.text } else { t.muted };
    let name = section.label();
    let trailing = if needs > 0 {
        console::count_pill(t, needs, chosen).a11y_hidden()
    } else {
        text(shortcut(section))
            .font(ty::PILL)
            .color(t.faint)
            .a11y_hidden()
    };
    let r = row()
        .key(format!("sidebar/section/{}", name.to_lowercase()))
        .role("tab")
        .label(if needs > 0 {
            format!(
                "{name}, {needs} need{} you",
                if needs == 1 { "s" } else { "" }
            )
        } else {
            name.to_owned()
        })
        .help(name.to_owned())
        .help_keys([HelpKey::cmd(), HelpKey::text(shortcut_key(section))])
        .a11y_selected(chosen)
        .hit()
        .w_full()
        .h(ROW_H)
        .px(space::S)
        .gap(space::S)
        .center_y()
        .radius(space::CORNER)
        .continuous_corners()
        .hover_fill(t.raised)
        .press_fill(t.edge)
        .children(chosen.then(|| console::selection_fill(t, "sidebar/sections")))
        .child(icons::icon(section_icon(section), ink, ICON).key("icon"))
        .child(
            text(name.to_owned())
                .key("name")
                .font(ty::TITLE)
                .color(ink)
                .a11y_hidden(),
        )
        .child(el().key("gap").grow(1.0))
        .child(trailing.key("trailing"))
        .on_press(move |s: &mut State| {
            s.go(section);
            s.parts = false;
            s.search.open = false;
        });
    console::quick(console::focusable(r, t))
}

fn heading(t: &Tokens, words: &str, count: Option<usize>) -> El {
    let mut r = row()
        .key("sidebar/repos/title")
        .w_full()
        .h(HEADING_H)
        .px(space::M + space::XS)
        .gap(space::S)
        .center_y()
        .role("heading")
        .level(2)
        .label(words.to_owned())
        .child(
            text(words.to_owned())
                .font(ty::SECTION)
                .color(t.muted)
                .a11y_hidden(),
        )
        .child(el().grow(1.0));
    if let Some(n) = count {
        r = r.child(
            text(n.to_string())
                .font(ty::PILL)
                .color(t.faint)
                .a11y_hidden(),
        );
    }
    r
}

fn overview_error(s: &State) -> Option<&crate::ui::error::AppError> {
    match &s.data {
        Loadable::Failed(e) => Some(e),
        Loadable::Ready(h) | Loadable::Stale(h, _) => h.overview.as_ref().err(),
        _ => None,
    }
}

fn repos_frame(t: &Tokens) -> El {
    col()
        .key("sidebar/repos")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.edge)
        .pt(space::S)
}

fn repositories(t: &Tokens, s: &State) -> El {
    let section = repos_frame(t);
    let Some(d) = s.overview() else {
        let section = section.child(heading(t, "Repositories", None));
        if let Some(e) = overview_error(s) {
            let words = crate::ui::error::presentation(e).headline;
            return section.child(
                row()
                    .key("sidebar/repos/failed")
                    .w_full()
                    .px(space::M + space::XS)
                    .pt(space::XS)
                    .gap(space::S)
                    .center_y()
                    .child(crate::ui::state::mark(t, Tone::Bad))
                    .child(
                        text(words)
                            .font(ty::BODY)
                            .color(t.muted)
                            .wrap()
                            .grow(1.0)
                            .min_w(0.0),
                    ),
            );
        }
        let kit = t.kit();
        let mut rows = col()
            .key("sidebar/repos/loading")
            .w_full()
            .px(space::M + space::XS)
            .gap(space::M)
            .pt(space::S);
        if s.skeleton {
            for w in SKELETON_ROWS {
                rows = rows.child(console::skeleton_bar(t, &kit, w, 10.0));
            }
        }
        return section.child(rows);
    };
    let (print, all) = s.map_blocks_versioned();
    let on_home = s.section == Section::Home;
    let selected = if on_home {
        s.home_view.selected.clone()
    } else {
        None
    };
    let hover = if on_home { s.home_view.hover } else { None };
    let other = d.other_folders;
    let folders: Vec<(crate::ui::map::Id, std::path::PathBuf)> = d
        .repositories
        .iter()
        .filter_map(|r| Some((crate::ui::map::Id::of(r), r.folder.clone()?)))
        .collect();
    rune::memo(
        "sidebar/repositories",
        (print, other, selected.clone(), hover, t.dark),
        move || repo_list(t, &all, &folders, selected, hover, other),
    )
}

fn repo_list(
    t: &Tokens,
    all: &[Block],
    folders: &[(crate::ui::map::Id, std::path::PathBuf)],
    selected: Option<crate::ui::map::Id>,
    hover: Option<usize>,
    other: usize,
) -> El {
    let blocks = busiest_first(all);
    let section = repos_frame(t).child(heading(t, "Repositories", Some(blocks.len())));
    if blocks.is_empty() {
        let words = match other {
            0 => "Repositories appear as your agents work in them".to_owned(),
            n => format!(
                "Repositories appear as your agents work in them. {n} session{} in other folders so far.",
                if n == 1 { "" } else { "s" }
            ),
        };
        return section.child(
            el().key("sidebar/repos/empty")
                .w_full()
                .px(space::M + space::XS)
                .pt(space::XS)
                .child(text(words).font(ty::BODY).color(t.muted).wrap().w_full()),
        );
    }
    let mut list = col()
        .key("sidebar/repos/list")
        .role("list")
        .label("Repositories")
        .focus_group()
        .w_full()
        .px(space::S)
        .pb(space::S);
    for b in blocks.iter().copied() {
        let chosen = selected.as_ref() == Some(&b.id);
        let hovered = hover == Some(b.index);
        let folder = folders
            .iter()
            .find(|(id, _)| *id == b.id)
            .map(|(_, f)| f.clone());
        list = list.child(repo_row(t, b, chosen, hovered, folder));
    }
    if other > 0 {
        list = list.child(
            row()
                .key("sidebar/repos/other")
                .w_full()
                .h(REPO_H)
                .px(space::S)
                .center_y()
                .child(
                    text(format!(
                        "{} session{} in other folders",
                        other,
                        if other == 1 { "" } else { "s" }
                    ))
                    .font(ty::BODY)
                    .color(t.faint)
                    .truncate(),
                ),
        );
    }
    section.child(
        col()
            .key("sidebar/repos/scroll")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec::default())
            .scroll_edge_fade(space::SCROLL_FADE)
            .child(list),
    )
}

fn repo_menu(folder: bool) -> PopupMenu {
    PopupMenu::new()
        .item(PopupItem::new("show", "Show on Home").symbol("map"))
        .item(
            PopupItem::new("finder", "Open in Finder")
                .symbol("folder")
                .enabled(folder),
        )
}

fn repo_row(
    t: &Tokens,
    b: &Block,
    chosen: bool,
    hovered: bool,
    folder: Option<std::path::PathBuf>,
) -> El {
    let index = b.index;
    let missed = b.missed();
    let name = if missed > 0 {
        format!(
            "{}, {} session{}, {missed} without memory",
            b.label,
            b.sessions,
            if b.sessions == 1 { "" } else { "s" }
        )
    } else {
        format!(
            "{}, {} session{}",
            b.label,
            b.sessions,
            if b.sessions == 1 { "" } else { "s" }
        )
    };
    let mark = if missed > 0 {
        crate::ui::state::ring(t, Tone::Bad, el().size(8.0, 8.0).radius(4.0))
    } else {
        el().size(8.0, 8.0)
    };
    let mut r = row()
        .key(format!("sidebar/repo/{index}"))
        .role("button")
        .label(name)
        .help(b.label.clone())
        .help_row(format!(
            "{} session{} · {} got their memory",
            b.sessions,
            if b.sessions == 1 { "" } else { "s" },
            b.covered
        ))
        .a11y_selected(chosen)
        .hit()
        .w_full()
        .h(REPO_H)
        .px(space::S)
        .gap(space::S)
        .center_y()
        .radius(space::CORNER)
        .continuous_corners()
        .hover_fill(t.raised)
        .press_fill(t.edge)
        .children(chosen.then(|| console::selection_fill(t, "sidebar/repos")))
        .child(
            text(b.label.clone())
                .key("name")
                .font(ty::BODY)
                .color(if chosen || hovered { t.text } else { t.muted })
                .truncate()
                .grow(1.0)
                .min_w(0.0)
                .a11y_hidden(),
        )
        .child(mark.key("mark").a11y_hidden())
        .child(
            text(b.sessions.to_string())
                .key("sessions")
                .font(ty::NUMBER)
                .color(t.faint)
                .a11y_hidden(),
        )
        .on_hover_change(move |s: &mut State, inside: bool, tx: &mut Tx| {
            s.hover_block(index, inside, tx)
        })
        .on_press(move |s: &mut State| s.open_block(index))
        .on_secondary_press(move |_: &mut State, at: PointerPress, tx: &mut Tx| {
            let folder = folder.clone();
            tx.popup_menu(
                repo_menu(folder.is_some()),
                at,
                move |s: &mut State, picked, tx: &mut Tx| match picked {
                    Some("show") => s.open_block(index),
                    Some("finder") => {
                        if let Some(f) = &folder {
                            let _ = tx.open_path(f);
                        }
                    }
                    _ => {}
                },
            );
        });
    if hovered && !chosen {
        r = r.fill(t.raised);
    }
    console::quick(console::focusable(r, t))
}

fn foot(t: &Tokens, s: &State) -> El {
    let read = Read {
        at: s.read_at,
        reading: s.asked_read && s.loader.is_pending(),
    };
    let mut foot = col()
        .key("sidebar/foot")
        .w_full()
        .px(space::L)
        .py(space::M)
        .gap(space::S)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.edge);
    if let Some(d) = s.overview() {
        foot = foot.child(
            row()
                .key("sidebar/nightly")
                .w_full()
                .gap(space::S)
                .center_y()
                .label(format!("Next nightly run at {}", d.dream_at))
                .child(
                    text("Nightly run")
                        .font(ty::BODY)
                        .color(t.muted)
                        .a11y_hidden(),
                )
                .child(el().grow(1.0))
                .child(
                    text(d.dream_at.clone())
                        .font(ty::NUMBER)
                        .color(t.muted)
                        .a11y_hidden(),
                ),
        );
        let reading = Reading::of(&d.hooks);
        let pill = console::pill_with(t, reading.words.as_str(), Some(reading.dot(t)))
            .key("sidebar/hooks")
            .w_full()
            .px(space::S)
            .mx(-space::S)
            .role("button")
            .label(reading.full.clone())
            .help(reading.full)
            .hit()
            .radius(space::CORNER)
            .continuous_corners()
            .hover_fill(t.raised)
            .press_border(t.text)
            .on_press(|s: &mut State, tx: &mut Tx| s.open_home(Tab::Hooks, tx));
        foot = foot.child(console::quick(console::focusable(pill, t)));
    }
    let when = read.words().unwrap_or_else(|| "Not read yet".to_owned());
    foot.child(
        row()
            .key("sidebar/read-row")
            .w_full()
            .gap(space::S)
            .center_y()
            .child(
                text(when)
                    .font(ty::READING)
                    .color(t.faint)
                    .nowrap()
                    .a11y_hidden(),
            )
            .child(el().grow(1.0))
            .child(
                crate::ui::button::Button::new(
                    t,
                    "sidebar/read",
                    "Read again",
                    crate::ui::button::Tier::Quiet,
                )
                .compact()
                .enabled(!read.reading)
                .build()
                .label(match read.words() {
                    Some(w) if !read.reading => format!("{w}. Read again"),
                    Some(_) => "Reading the home".to_owned(),
                    None => "Read again".to_owned(),
                })
                .help("Read again")
                .help_keys([HelpKey::cmd(), HelpKey::text("R")])
                .on_press(|s: &mut State| {
                    s.asked_read = true;
                    s.reload();
                }),
            ),
    )
}
