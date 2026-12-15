use rune::{
    Cursor, Drag, El, HelpKey, Key, KeyEvent, Phase, PointerPress, PopupItem, PopupMenu,
    ScrollSpec, Shape, Tx, canvas_with, col, el, row, text,
};

use crate::State;
use crate::data::Tone;
use crate::home::Tab;
use crate::shell::{Read, Reading, Section, TOP_BAR};
use crate::tokens::{Tokens, space};
use crate::ui::console;
use crate::ui::icons::{self, Icon};
use crate::ui::map::Block;
use crate::ui::state::Loadable;
use crate::ui::ty;

pub const WIDTH: f32 = 248.0;
pub const WIDTH_MIN: f32 = 200.0;
pub const WIDTH_MAX: f32 = 400.0;
pub const COLLAPSE_BELOW: f32 = 150.0;
pub const GRIP: f32 = 6.0;
pub const FITS_FROM: f32 = 900.0;
const ROW_H: f32 = 32.0;
const REPO_H: f32 = 30.0;
const SEARCH_H: f32 = 30.0;
const ICON: f32 = 18.0;
const HEADING_H: f32 = 26.0;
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
        if self.sidebar_shown() {
            self.sidebar_size
        } else {
            0.0
        }
    }

    pub fn reset_sidebar_width(&mut self) {
        self.sidebar_size = WIDTH;
        self.prefs.set_sidebar_width(WIDTH);
    }

    fn drag_sidebar(&mut self, d: &mut Drag, tx: &mut Tx) {
        match d.phase {
            Phase::Down => {
                if d.clicks >= 2 {
                    self.reset_sidebar_width();
                    self.sidebar_grab = None;
                } else {
                    self.sidebar_grab = Some(self.sidebar_size);
                }
                tx.instant();
            }
            Phase::Move => {
                if let Some(start) = self.sidebar_grab {
                    self.sidebar_size = match dragged(start, d.dx) {
                        Dragged::Width(w) => w,
                        Dragged::Collapse => WIDTH_MIN,
                    };
                    tx.instant();
                }
            }
            Phase::Up => {
                let Some(start) = self.sidebar_grab.take() else {
                    return;
                };
                tx.instant();
                if d.cancelled() {
                    self.sidebar_size = start;
                    return;
                }
                match dragged(start, d.dx) {
                    Dragged::Width(w) => {
                        self.sidebar_size = w;
                        self.prefs.set_sidebar_width(w);
                    }
                    Dragged::Collapse => {
                        self.sidebar_size = start;
                        self.toggle_sidebar();
                    }
                }
            }
        }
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dragged {
    Width(f32),
    Collapse,
}

pub fn dragged(start: f32, dx: f32) -> Dragged {
    let wanted = start + dx;
    if wanted < COLLAPSE_BELOW {
        Dragged::Collapse
    } else {
        Dragged::Width(wanted.clamp(WIDTH_MIN, WIDTH_MAX))
    }
}

pub fn valid_width(stored: f64) -> f32 {
    let w = stored as f32;
    if stored.is_finite() && (WIDTH_MIN..=WIDTH_MAX).contains(&w) {
        w
    } else {
        WIDTH
    }
}

pub fn grip(s: &State) -> El {
    el().key("sidebar/grip")
        .pin(
            Some(s.sidebar_width() - GRIP / 2.0),
            Some(0.0),
            None,
            Some(0.0),
        )
        .w(GRIP)
        .hit()
        .cursor(Cursor::ResizeEw)
        .on_drag(|s: &mut State, d: &mut Drag, tx: &mut Tx| s.drag_sidebar(d, tx))
}

pub fn build(t: &Tokens, s: &State, inset: f32) -> El {
    col()
        .key("sidebar")
        .w(s.sidebar_size)
        .h_full()
        .fill(t.frame)
        .border_sides([0.0, 1.0, 0.0, 0.0], t.edge)
        .child(masthead(t, inset))
        .child(search(t))
        .child(sections(t, s))
        .child(repositories(t, s))
        .child(foot(t, s))
}

const APP_ICON: f32 = 22.0;

fn masthead(t: &Tokens, inset: f32) -> El {
    row()
        .key("sidebar/top")
        .w_full()
        .h(TOP_BAR)
        .center_y()
        .window_drag()
        .child(el().w(inset + space::S))
        .child(
            row()
                .key("name")
                .gap(space::S)
                .center_y()
                .child(console::app_icon(t, APP_ICON))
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
        Section::Memory => Icon::Memory,
        Section::Loadout => Icon::Loadout,
        Section::Activity => Icon::Activity,
        Section::Settings => Icon::Settings,
        Section::Home => Icon::Home,
    }
}

fn shortcut(section: Section) -> &'static str {
    match section {
        Section::Memory => "⌘2",
        Section::Loadout => "⌘3",
        Section::Activity => "⌘5",
        Section::Settings => "⌘,",
        Section::Home => "⌘1",
    }
}

fn shortcut_key(section: Section) -> &'static str {
    match section {
        Section::Memory => "2",
        Section::Loadout => "3",
        Section::Activity => "5",
        Section::Settings => ",",
        Section::Home => "1",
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
    let busiest = blocks.iter().map(|b| b.sessions).max().unwrap_or(1).max(1);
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
        list = list.child(repo_row(t, b, busiest, chosen, hovered, folder));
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

pub fn block_height(sessions: usize, busiest: usize) -> f32 {
    let share = sessions as f32 / busiest.max(1) as f32;
    (BLOCK_LOW + (BLOCK_HIGH - BLOCK_LOW) * share.clamp(0.0, 1.0)).round()
}

const BLOCK_LOW: f32 = 2.0;
const BLOCK_HIGH: f32 = 8.0;
const BLOCK_GLYPH: f32 = 18.0;

fn mini_block(t: &Tokens, height: f32, lit: bool) -> El {
    let faces = t.block;
    let edge = if lit { t.text } else { t.edge_strong };
    canvas_with(move |[w, hh], _| {
        let half = (w - 2.0) / 2.0;
        let m = w / 2.0;
        let rise = half / 2.0;
        let base = hh - 1.0;
        let top = base - height - 2.0 * rise;
        let (l, r) = (m - half, m + half);
        let up = [
            [m, top],
            [r, top + rise],
            [m, top + 2.0 * rise],
            [l, top + rise],
        ];
        let left = [
            [l, top + rise],
            [m, top + 2.0 * rise],
            [m, base],
            [l, base - rise],
        ];
        let right = [
            [m, top + 2.0 * rise],
            [r, top + rise],
            [r, base - rise],
            [m, base],
        ];
        Shape::new()
            .fill(left, faces[1])
            .fill(right, faces[2])
            .fill(up, faces[0])
            .stroke(
                vec![
                    [m, top],
                    [r, top + rise],
                    [r, base - rise],
                    [m, base],
                    [l, base - rise],
                    [l, top + rise],
                    [m, top],
                ],
                0.75,
                edge,
            )
            .stroke(
                vec![[l, top + rise], [m, top + 2.0 * rise], [r, top + rise]],
                0.75,
                edge,
            )
            .stroke(vec![[m, top + 2.0 * rise], [m, base]], 0.75, edge)
    })
    .size(BLOCK_GLYPH, BLOCK_GLYPH)
    .a11y_hidden()
}

fn repo_row(
    t: &Tokens,
    b: &Block,
    busiest: usize,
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
        row()
            .gap(space::XS)
            .center_y()
            .child(crate::ui::state::ring(
                t,
                Tone::Bad,
                el().size(7.0, 7.0).radius(3.5),
            ))
            .child(
                text(format!("{missed} missed"))
                    .font(ty::CAPTION)
                    .color(t.text),
            )
    } else {
        el()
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
        .child(mini_block(
            t,
            block_height(b.sessions, busiest),
            chosen || hovered,
        ))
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

const FOOT_ROW: f32 = 30.0;

fn foot_row(t: &Tokens, key: &str, lead: El, words: El) -> El {
    row()
        .key(key.to_owned())
        .w_full()
        .h(FOOT_ROW)
        .px(space::S)
        .gap(space::S)
        .center_y()
        .radius(space::CORNER)
        .continuous_corners()
        .child(
            row()
                .size(space::LIST_ICON, space::LIST_ICON)
                .center()
                .a11y_hidden()
                .child(lead),
        )
        .child(words.grow(1.0).min_w(0.0))
        .press_fill(t.edge)
}

fn foot(t: &Tokens, s: &State) -> El {
    let read = Read {
        at: s.read_at,
        reading: s.asked_read && s.loader.is_pending(),
    };
    let mut foot = col()
        .key("sidebar/foot")
        .w_full()
        .px(space::L - space::S)
        .py(space::S)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.edge);
    if let Some(d) = s.overview() {
        foot = foot.child(
            foot_row(
                t,
                "sidebar/nightly",
                icons::icon(Icon::Schedule, t.muted, space::LIST_ICON),
                text("Nightly run")
                    .font(ty::BODY)
                    .color(t.muted)
                    .truncate()
                    .a11y_hidden(),
            )
            .label(format!("Next nightly run at {}", d.dream_at))
            .child(
                text(d.dream_at.clone())
                    .font(ty::NUMBER)
                    .color(t.text)
                    .a11y_hidden(),
            ),
        );
        let reading = Reading::of(&d.hooks);
        let pill = foot_row(
            t,
            "sidebar/hooks",
            reading.dot(t),
            text(reading.words.clone())
                .font(ty::BODY)
                .color(t.text)
                .truncate()
                .a11y_hidden(),
        )
        .role("button")
        .label(reading.full.clone())
        .help(reading.full)
        .hit()
        .hover_fill(t.raised)
        .on_press(|s: &mut State, tx: &mut Tx| s.open_home(Tab::Hooks, tx));
        foot = foot.child(console::quick(console::focusable(pill, t)));
    }
    let when = match (read.reading, read.words()) {
        (true, _) => "Reading\u{2026}".to_owned(),
        (false, Some(w)) => w,
        (false, None) => "Not read yet".to_owned(),
    };
    let mut again = foot_row(
        t,
        "sidebar/read",
        icons::icon(
            Icon::Refresh,
            if read.reading { t.faint } else { t.muted },
            space::LIST_ICON,
        ),
        text(when)
            .font(ty::BODY)
            .color(t.muted)
            .truncate()
            .a11y_hidden(),
    )
    .role("button")
    .label(match read.words() {
        Some(w) if !read.reading => format!("{w}. Read again"),
        Some(_) => "Reading the home".to_owned(),
        None => "Read again".to_owned(),
    })
    .help("Read again")
    .help_keys([HelpKey::cmd(), HelpKey::text("R")])
    .child(
        text("Read again")
            .font(ty::BODY)
            .color(if read.reading { t.faint } else { t.text })
            .a11y_hidden(),
    );
    if !read.reading {
        again = again.hit().hover_fill(t.raised).on_press(|s: &mut State| {
            s.asked_read = true;
            s.reload();
        });
    }
    foot.child(console::quick(console::focusable(again, t)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repository_block_grows_with_its_share_of_sessions() {
        assert_eq!(block_height(23, 23), BLOCK_HIGH);
        assert_eq!(block_height(0, 23), BLOCK_LOW);
        assert_eq!(block_height(5, 0), BLOCK_HIGH);
        assert!(block_height(6, 23) < block_height(14, 23));
    }

    #[test]
    fn a_drag_changes_the_width_by_the_pointers_travel() {
        assert_eq!(dragged(WIDTH, 40.0), Dragged::Width(WIDTH + 40.0));
        assert_eq!(dragged(WIDTH, -20.0), Dragged::Width(WIDTH - 20.0));
        assert_eq!(dragged(WIDTH, 0.0), Dragged::Width(WIDTH));
    }

    #[test]
    fn the_width_stays_between_the_least_and_the_most() {
        assert_eq!(dragged(WIDTH, 500.0), Dragged::Width(WIDTH_MAX));
        assert_eq!(
            dragged(WIDTH, -WIDTH + WIDTH_MIN - 10.0),
            Dragged::Width(WIDTH_MIN)
        );
        assert_eq!(
            dragged(WIDTH, -(WIDTH - COLLAPSE_BELOW) + 1.0),
            Dragged::Width(WIDTH_MIN)
        );
    }

    #[test]
    fn a_drag_well_below_the_least_collapses_the_sidebar() {
        assert_eq!(
            dragged(WIDTH, -(WIDTH - COLLAPSE_BELOW) - 1.0),
            Dragged::Collapse
        );
        assert_eq!(dragged(WIDTH, -WIDTH), Dragged::Collapse);
        assert_eq!(dragged(WIDTH_MAX, -300.0), Dragged::Collapse);
    }

    #[test]
    fn a_stored_width_outside_the_range_or_not_a_number_means_the_default() {
        for good in [WIDTH_MIN, 264.0, WIDTH_MAX] {
            assert_eq!(valid_width(f64::from(good)), good);
        }
        for bad in [
            0.0,
            -232.0,
            f64::from(WIDTH_MIN) - 1.0,
            f64::from(WIDTH_MAX) + 1.0,
            f64::NAN,
            f64::INFINITY,
        ] {
            assert_eq!(valid_width(bad), WIDTH, "{bad}");
        }
    }

    #[test]
    fn the_default_sits_inside_the_range() {
        const { assert!(WIDTH_MIN <= WIDTH && WIDTH <= WIDTH_MAX) };
        const { assert!(COLLAPSE_BELOW < WIDTH_MIN) };
    }
}
