use std::time::Instant;

use rune::{El, ScrollSpec, col, el, row, text, text_input};

use crate::State;
use crate::actions::Sheet;
use crate::data::{Overview, Quote, RuleRow};
use crate::loadout_edit::when;
use crate::memory::{
    self, Entry, Phase, PlaceCount, Sort, command, count_words, history, place_words,
    retired_words, visible,
};
use crate::tokens::{Tokens, space};
use crate::ui::button::{Button, Dismiss, Tier, screen_primary};
use crate::ui::console::{self, ModalHeight};
use crate::ui::error::{ActionKind, failure_action};
use crate::ui::icons::Icon;
use crate::ui::rows::{middle_truncate, segmented};
use crate::ui::state::{self, BlockSize, EmptyKind, Preview};
use crate::ui::ty;

const FILTERS_W: f32 = 208.0;
const DETAIL_W: f32 = 384.0;
const DETAIL_BESIDE_W: f32 = 340.0;
const WIDE_FROM: f32 = 900.0;
const BESIDE_FROM: f32 = 640.0;
const ROW_H: f32 = 52.0;
const OPTION_H: f32 = 32.0;
const FIELD_H: f32 = 32.0;
const QUOTES_SHOWN: usize = 5;
const QUOTE_CHARS: usize = 240;
const SESSION_CHARS: usize = 14;
const PLACES_SHOWN: usize = 8;
const SHEET_W: f32 = 560.0;
const SHEET_H: f32 = 520.0;
const SHEET_SCROLL_H: f32 = 410.0;
const EDITOR_H: f32 = 140.0;
const SORTS: [(&str, Sort); 2] = [("Newest", Sort::Changed), ("Most seen", Sort::Sessions)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Wide,
    Beside,
    Narrow,
}

pub fn layout(width: f32) -> Layout {
    if width >= WIDE_FROM {
        Layout::Wide
    } else if width >= BESIDE_FROM {
        Layout::Beside
    } else {
        Layout::Narrow
    }
}

pub fn screen(t: &Tokens, s: &State) -> El {
    state::view(
        t,
        "memory",
        &s.data,
        Instant::now(),
        || skeleton(t, s.skeleton, layout(s.memory_w.get())),
        |_| el(),
        failure_action(t, "memory/failure"),
        |d| {
            state::part(
                t,
                "memory/data",
                &d.overview,
                failure_action(t, "memory/data/failure"),
                |o| loaded(t, s, o),
            )
        },
    )
}

fn loaded(t: &Tokens, s: &State, o: &Overview) -> El {
    let lay = layout(s.memory_w.get());
    let entries = visible(&o.rules, &s.memory);
    let current = memory::chosen(&entries, &s.memory);
    let list = list_tile(t, s, o, &entries, current.map(|c| c.row.id.as_str()), lay);
    match lay {
        Layout::Wide => row()
            .key("memory")
            .w_full()
            .h_full()
            .gap(space::L)
            .child(filters_tile(t, s, o))
            .child(list)
            .child(detail_tile(t, s, o, current, DETAIL_W)),
        Layout::Beside => col()
            .key("memory")
            .w_full()
            .h_full()
            .gap(space::M)
            .child(filter_row(t, s, o))
            .child(
                row()
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .gap(space::L)
                    .child(list)
                    .child(detail_tile(t, s, o, current, DETAIL_BESIDE_W)),
            ),
        Layout::Narrow => col()
            .key("memory")
            .w_full()
            .h_full()
            .gap(space::M)
            .child(filter_row(t, s, o))
            .child(list),
    }
}

fn option_row(
    t: &Tokens,
    key: String,
    label: &str,
    count: usize,
    selected: bool,
    press: impl Fn(&mut State) + Send + Sync + 'static,
) -> El {
    let group = if key.starts_with("memory/state/") {
        "memory/filters/state"
    } else {
        "memory/filters/place"
    };
    let ink = if selected { t.text } else { t.muted };
    let e = row()
        .key(key)
        .role("radio-button")
        .label(format!("{label}, {}", count_words(count)))
        .a11y_selected(selected)
        .focusable(true)
        .hit()
        .w_full()
        .h(OPTION_H)
        .px(space::S)
        .gap(space::S)
        .center_y()
        .radius(space::CORNER)
        .continuous_corners()
        .hover_fill(t.raised)
        .press_fill(t.edge)
        .focus_ring(space::FOCUS_WEIGHT, space::FOCUS_OFFSET, t.text)
        .children(selected.then(|| console::selection_fill(t, group)))
        .child(
            text(label.to_owned())
                .font(ty::ROW)
                .color(ink)
                .truncate()
                .grow(1.0)
                .min_w(0.0)
                .a11y_hidden(),
        )
        .child(
            text(count.to_string())
                .font(ty::READING)
                .color(t.muted)
                .a11y_hidden(),
        )
        .on_press(press);
    console::quick(e)
}

fn facet_title(t: &Tokens, name: &str) -> El {
    text(name.to_owned())
        .font(ty::SECTION)
        .color(t.muted)
        .role("heading")
        .level(3)
        .px(space::S)
}

fn state_options(s: &State, o: &Overview) -> Vec<(&'static str, Option<Phase>, usize)> {
    let c = memory::counts(&o.rules, &s.memory.place);
    vec![
        ("In use and waiting", None, c.active()),
        (Phase::InUse.label(), Some(Phase::InUse), c.in_use),
        (Phase::Waiting.label(), Some(Phase::Waiting), c.waiting),
        (Phase::Retired.label(), Some(Phase::Retired), c.retired),
    ]
}

fn place_options(s: &State, o: &Overview) -> (usize, Vec<PlaceCount>) {
    let all = memory::counts(&o.rules, &None).shown(s.memory.phase);
    (all, memory::places(o, s.memory.phase))
}

fn filters_tile(t: &Tokens, s: &State, o: &Overview) -> El {
    let mut states = col()
        .key("memory/filters/state")
        .role("radio-group")
        .label("State")
        .focus_group()
        .w_full()
        .gap(space::TIGHT);
    for (label, phase, n) in state_options(s, o) {
        let key = format!("memory/state/{}", phase.map_or("current", Phase::key));
        states = states.child(option_row(
            t,
            key,
            label,
            n,
            s.memory.phase == phase,
            move |s: &mut State| s.choose_phase(phase),
        ));
    }
    let (all, places) = place_options(s, o);
    let mut scopes = col()
        .key("memory/filters/place")
        .role("radio-group")
        .label("Scope")
        .focus_group()
        .w_full()
        .gap(space::TIGHT)
        .child(option_row(
            t,
            "memory/place/all".to_owned(),
            "All places",
            all,
            s.memory.place.is_none(),
            |s: &mut State| s.choose_place(None),
        ));
    for p in places {
        let selected = s.memory.place.as_ref() == Some(&p.place);
        let key = format!("memory/place/{}", p.place.key());
        let place = p.place.clone();
        scopes = scopes.child(option_row(
            t,
            key,
            &p.label,
            p.count,
            selected,
            move |s: &mut State| s.choose_place(Some(place.clone())),
        ));
    }
    console::panel(t)
        .key("tile/memory/filters")
        .w(FILTERS_W)
        .h_full()
        .gap(space::M)
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .gap(space::M)
                .scroll(ScrollSpec::default())
                .scroll_edge_fade(space::SCROLL_FADE)
                .child(facet_title(t, "State"))
                .child(states)
                .child(facet_title(t, "Scope"))
                .child(scopes),
        )
}

pub fn capsule(
    t: &Tokens,
    key: String,
    label: &str,
    selected: bool,
    press: impl Fn(&mut State) + Send + Sync + 'static,
) -> El {
    let e = row()
        .key(key)
        .role("radio-button")
        .label(label.to_owned())
        .a11y_selected(selected)
        .focusable(true)
        .hit()
        .h(space::CONTROL_COMPACT + space::XS)
        .px(space::M)
        .center()
        .radius(space::CORNER)
        .continuous_corners()
        .fill(if selected { t.edge } else { t.canvas })
        .border(
            space::HAIRLINE,
            if selected { t.edge_strong } else { t.edge },
        )
        .hover_fill(t.raised)
        .press_fill(t.edge)
        .focus_ring(space::FOCUS_WEIGHT, space::FOCUS_OFFSET, t.text)
        .child(
            text(label.to_owned())
                .font(ty::TITLE)
                .color(if selected { t.text } else { t.muted })
                .a11y_hidden(),
        )
        .on_press(press);
    console::quick(e)
}

fn filter_row(t: &Tokens, s: &State, o: &Overview) -> El {
    let names: Vec<(String, bool)> = state_options(s, o)
        .into_iter()
        .map(|(label, phase, n)| (format!("{label} {n}"), s.memory.phase == phase))
        .collect();
    let options: Vec<(&str, bool)> = names.iter().map(|(n, on)| (n.as_str(), *on)).collect();
    let phases: Vec<Option<Phase>> = state_options(s, o).into_iter().map(|(_, p, _)| p).collect();
    let states = segmented(
        t,
        "memory/states",
        "State",
        &options,
        move |s: &mut State, _tx: &mut rune::Tx, i: usize| s.choose_phase(phases[i]),
    );
    let (all, places) = place_options(s, o);
    let mut scopes = row()
        .key("memory/places")
        .role("radio-group")
        .label("Scope")
        .focus_group()
        .w_full()
        .gap(space::S)
        .flex_wrap()
        .child(capsule(
            t,
            "memory/place/all".to_owned(),
            &format!("All places {all}"),
            s.memory.place.is_none(),
            |s: &mut State| s.choose_place(None),
        ));
    for p in places.into_iter().take(PLACES_SHOWN) {
        let selected = s.memory.place.as_ref() == Some(&p.place);
        let place = p.place.clone();
        scopes = scopes.child(capsule(
            t,
            format!("memory/place/{}", p.place.key()),
            &format!("{} {}", p.label, p.count),
            selected,
            move |s: &mut State| s.choose_place(Some(place.clone())),
        ));
    }
    col()
        .key("memory/filter-row")
        .w_full()
        .gap(space::S)
        .child(row().w_full().child(states))
        .child(scopes)
}

fn search_field(t: &Tokens, s: &State) -> El {
    let input = text_input(&s.memory.query, ty::BODY)
        .key("memory/search")
        .color(t.text)
        .label("Search memory")
        .placeholder("Search", t.faint)
        .w_full()
        .on_edit(|s: &mut State| &mut s.memory.query);
    row()
        .key("memory/search/field")
        .grow(1.0)
        .min_w(0.0)
        .h(FIELD_H)
        .px(space::S)
        .gap(space::S)
        .center_y()
        .radius(space::CORNER)
        .continuous_corners()
        .fill(t.canvas)
        .border(space::HAIRLINE, t.edge)
        .focus_within_ring(space::FOCUS_WEIGHT, space::FOCUS_OFFSET, t.text)
        .child(console::search_glyph(t))
        .child(input.grow(1.0).min_w(0.0))
        .child(
            text("\u{2318}F")
                .font(ty::PILL)
                .color(t.faint)
                .a11y_hidden(),
        )
}

fn sort_control(t: &Tokens, s: &State) -> El {
    let options: Vec<(&str, bool)> = SORTS
        .iter()
        .map(|(name, sort)| (*name, s.memory.sort == *sort))
        .collect();
    segmented(
        t,
        "memory/sort",
        "Sort",
        &options,
        |s: &mut State, _tx: &mut rune::Tx, i: usize| s.memory.sort = SORTS[i].1,
    )
}

fn list_tile(
    t: &Tokens,
    s: &State,
    o: &Overview,
    entries: &[Entry<'_>],
    current: Option<&str>,
    lay: Layout,
) -> El {
    let title = console::panel_title(t, &count_words(entries.len()), None);
    let body = if entries.is_empty() {
        empty_block(t, s, o)
    } else {
        let spans = s.memory.phase.is_none();
        let mut list = col()
            .key("memory/list")
            .role("list")
            .label("Rules")
            .focus_group()
            .w_full()
            .gap(space::TIGHT);
        for e in entries {
            list = list.child(rule_row(
                t,
                o,
                *e,
                current == Some(e.row.id.as_str()),
                spans,
                lay == Layout::Narrow,
            ));
        }
        col()
            .key("memory/scroll")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec::default())
            .scroll_edge_fade(space::SCROLL_FADE)
            .child(list)
    };
    console::panel(t)
        .key("tile/memory/list")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .gap(space::M)
        .child(title)
        .child(
            row()
                .w_full()
                .gap(space::S)
                .center_y()
                .child(search_field(t, s))
                .child(sort_control(t, s)),
        )
        .child(body)
}

fn rule_row(
    t: &Tokens,
    o: &Overview,
    e: Entry<'_>,
    selected: bool,
    spans: bool,
    opens_sheet: bool,
) -> El {
    let r = e.row;
    let id = r.id.clone();
    let place = place_words(o, r);
    let when_words = when(&r.updated);
    let mark = match e.phase {
        Phase::InUse => None,
        Phase::Waiting if spans => Some("Waiting"),
        Phase::Waiting => None,
        Phase::Retired => Some(retired_words(r)),
    };
    let title = if r.title.trim().is_empty() {
        r.heading_and_rest(90).0
    } else {
        r.title.trim().to_owned()
    };
    let mut label = format!("{title}. {place}, {when_words}");
    if let Some(m) = mark {
        label = format!("{label}. {m}");
    }
    let mut line = row()
        .key(format!("memory/row/{}", r.id))
        .role("button")
        .label(label)
        .a11y_selected(selected)
        .focusable(true)
        .hit()
        .w_full()
        .h(ROW_H)
        .px(space::M)
        .gap(space::M)
        .center_y()
        .radius(space::CORNER)
        .continuous_corners()
        .hover_fill(t.raised)
        .press_fill(t.edge)
        .focus_ring(space::FOCUS_WEIGHT, space::FOCUS_OFFSET, t.text)
        .children(selected.then(|| console::selection_fill(t, "memory/list")))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(space::TIGHT)
                .child(
                    text(title)
                        .font(ty::ROW)
                        .color(t.text)
                        .truncate()
                        .w_full()
                        .a11y_hidden(),
                )
                .child(
                    text(format!("{place}, {when_words}"))
                        .font(ty::CAPTION)
                        .color(t.muted)
                        .truncate()
                        .w_full()
                        .a11y_hidden(),
                ),
        );
    if let Some(m) = mark {
        line = line.child(
            text(m.to_owned())
                .font(ty::CAPTION)
                .color(t.muted)
                .nowrap()
                .a11y_hidden(),
        );
    }
    let sheet = format!("memory/row/{}", r.id);
    console::quick(line.on_press(move |s: &mut State| {
        s.select_rule(&id);
        if opens_sheet {
            s.acts.sheet = Some(Sheet::Memory {
                trigger: sheet.clone(),
            });
        }
    }))
}

fn go_button(t: &Tokens, key: &str, label: &str, phase: Option<Phase>) -> El {
    Button::new(t, key, label, Tier::Secondary)
        .build()
        .on_press(move |s: &mut State| s.choose_phase(phase))
}

fn empty_block(t: &Tokens, s: &State, o: &Overview) -> El {
    let c = memory::counts(&o.rules, &s.memory.place);
    let query = s.memory.query.text.trim();
    let (kind, headline, sentence, action): (EmptyKind, String, Option<&str>, Option<El>) =
        if memory::is_empty(&o.rules) {
            let run = screen_primary(t, "memory/empty/run", "Run now")
                .writes()
                .build()
                .on_press(|s: &mut State, tx: &mut rune::Tx| s.run_action(ActionKind::RunNow, tx));
            (
                EmptyKind::FirstUse,
                "Rules appear here".to_owned(),
                Some("Cyber drafts them from corrections you repeat across sessions."),
                Some(run),
            )
        } else if !query.is_empty() {
            (
                EmptyKind::NoResults,
                format!(
                    "No match for \u{201c}{}\u{201d}",
                    middle_truncate(query, 28)
                ),
                None,
                None,
            )
        } else if s.memory.place.is_some() && c.shown(s.memory.phase) == 0 {
            (
                EmptyKind::NoResults,
                "No rules in this place".to_owned(),
                Some("Choose All places to see the rest."),
                Some(
                    Button::new(t, "memory/empty/places", "Show all places", Tier::Secondary)
                        .build()
                        .on_press(|s: &mut State| s.choose_place(None)),
                ),
            )
        } else {
            match s.memory.phase {
                Some(Phase::Waiting) => (
                    EmptyKind::Cleared,
                    "No rules wait for you".to_owned(),
                    Some("New rules appear here after a run."),
                    None,
                ),
                Some(Phase::InUse) => (
                    EmptyKind::FirstUse,
                    "No rules in use yet".to_owned(),
                    Some("A rule you keep shows here."),
                    (c.waiting > 0).then(|| {
                        go_button(
                            t,
                            "memory/empty/waiting",
                            "Show waiting",
                            Some(Phase::Waiting),
                        )
                    }),
                ),
                Some(Phase::Retired) => (
                    EmptyKind::FirstUse,
                    "No rules retired".to_owned(),
                    Some("A rule you dismiss or undo shows here."),
                    None,
                ),
                None => (
                    EmptyKind::Cleared,
                    "Nothing in use or waiting".to_owned(),
                    Some("Retired rules show when you choose Retired."),
                    Some(go_button(
                        t,
                        "memory/empty/retired",
                        "Show retired",
                        Some(Phase::Retired),
                    )),
                ),
            }
        };
    let picture = (kind != EmptyKind::NoResults).then_some(Preview::Rows(3));
    state::block(
        t,
        "memory/empty",
        kind,
        picture,
        &headline,
        sentence,
        action,
        BlockSize::Full,
    )
}

fn heading(t: &Tokens, name: &str) -> El {
    text(name.to_owned())
        .font(ty::SECTION)
        .color(t.muted)
        .role("heading")
        .level(3)
}

fn fact(t: &Tokens, key: &str, name: &str, value: String) -> El {
    row()
        .key(key.to_owned())
        .role("group")
        .label(format!("{name}: {value}"))
        .w_full()
        .gap(space::M)
        .child(
            text(name.to_owned())
                .font(ty::BODY)
                .color(t.faint)
                .w(space::FACT_LABEL)
                .a11y_hidden(),
        )
        .child(
            text(value)
                .font(ty::BODY)
                .color(t.muted)
                .grow(1.0)
                .min_w(0.0)
                .wrap()
                .a11y_hidden(),
        )
}

fn quote_card(t: &Tokens, key: &str, q: &Quote) -> El {
    let said = crate::actions::short(&q.text, QUOTE_CHARS);
    let mut meta = row()
        .w_full()
        .gap(space::S)
        .center_y()
        .child(
            text(middle_truncate(&q.session, SESSION_CHARS))
                .font(ty::MONO)
                .color(t.muted)
                .nowrap()
                .a11y_hidden(),
        )
        .child(
            text(when(&q.at))
                .font(ty::CAPTION)
                .color(t.muted)
                .nowrap()
                .a11y_hidden(),
        );
    if let Some(p) = &q.project {
        meta = meta.child(
            text(p.clone())
                .font(ty::CAPTION)
                .color(t.muted)
                .truncate()
                .min_w(0.0)
                .a11y_hidden(),
        );
    }
    console::inset(t)
        .key(key.to_owned())
        .role("group")
        .label(format!("Evidence: {said}"))
        .w_full()
        .padding(space::M)
        .gap(space::S)
        .child(
            text(format!("\u{201c}{said}\u{201d}"))
                .font(ty::BODY)
                .color(t.text)
                .w_full()
                .wrap()
                .a11y_hidden(),
        )
        .child(meta)
}

fn evidence(t: &Tokens, r: &RuleRow) -> El {
    let mut out = col()
        .key("memory/evidence")
        .w_full()
        .gap(space::S)
        .child(heading(t, "Evidence"));
    if r.quotes.is_empty() {
        return out.child(
            text("No quote was kept for this rule.")
                .font(ty::BODY)
                .color(t.muted)
                .w_full()
                .wrap(),
        );
    }
    for (i, q) in r.quotes.iter().take(QUOTES_SHOWN).enumerate() {
        out = out.child(quote_card(t, &format!("memory/quote/{i}"), q));
    }
    let more = r.sessions.saturating_sub(r.quotes.len().min(QUOTES_SHOWN));
    if more > 0 {
        out = out.child(
            text(format!(
                "and {more} more session{}",
                if more == 1 { "" } else { "s" }
            ))
            .font(ty::BODY)
            .color(t.muted),
        );
    }
    out
}

fn history_block(t: &Tokens, r: &RuleRow) -> El {
    let mut out = col()
        .key("memory/history")
        .w_full()
        .gap(space::S)
        .child(heading(t, "History"));
    for (i, (words, at)) in history(r).into_iter().enumerate() {
        out = out.child(
            row()
                .key(format!("memory/history/{i}"))
                .role("group")
                .label(format!("{words}, {}", when(&at)))
                .w_full()
                .gap(space::M)
                .child(
                    text(words)
                        .font(ty::BODY)
                        .color(t.text)
                        .grow(1.0)
                        .min_w(0.0)
                        .wrap()
                        .a11y_hidden(),
                )
                .child(
                    text(when(&at))
                        .font(ty::BODY_NUMBER)
                        .color(t.muted)
                        .nowrap()
                        .a11y_hidden(),
                ),
        );
    }
    out
}

fn markers(t: &Tokens, o: &Overview, e: Entry<'_>) -> El {
    let mut out = row()
        .key("memory/markers")
        .w_full()
        .gap(space::M)
        .center_y()
        .flex_wrap()
        .child(console::pill(t, place_words(o, e.row), None));
    if e.row.from_you {
        out = out.child(console::pill(t, "From you", Some(t.bright)));
    }
    if e.phase == Phase::Retired {
        out = out.child(console::pill(t, retired_words(e.row), None));
    }
    out
}

fn editor(t: &Tokens, edit: &memory::Edit) -> El {
    let field = text_input(&edit.text, ty::BODY)
        .key("memory/edit/input")
        .label("Rule text")
        .color(t.text)
        .placeholder("The rule", t.faint)
        .return_inserts_newline(true)
        .autofocus()
        .w_full()
        .min_w(0.0)
        .min_h(EDITOR_H)
        .on_edit_opt(crate::loadout_view::edit_access(|s: &mut State| {
            s.memory.edit.as_mut().map(|e| &mut e.text)
        }));
    col()
        .key("memory/edit")
        .w_full()
        .gap(space::S)
        .child(
            col()
                .key("memory/edit/box")
                .w_full()
                .min_h(EDITOR_H)
                .padding(space::M)
                .radius(space::CORNER)
                .continuous_corners()
                .border(space::HAIRLINE, t.edge)
                .fill(t.well)
                .focus_within_ring(space::FOCUS_WEIGHT, space::FOCUS_OFFSET, t.text)
                .child(field),
        )
        .child(
            text("Editing the rule's text. Its title stays.")
                .font(ty::BODY)
                .color(t.muted)
                .w_full()
                .wrap(),
        )
}

fn copy_button(t: &Tokens, s: &State, row: &RuleRow, phase: Phase) -> El {
    let line = command(row, phase);
    rune_kit::CopyButton::new(line.clone())
        .icon(Icon::Copy.svg())
        .copied_icon(Icon::Done.svg())
        .copied_color(crate::ui::state::tone_color(t, crate::data::Tone::Ok))
        .icon_variant(rune_kit::IconButtonVariant::Ghost)
        .control_size(rune_kit::ControlSize::Small)
        .label("Copy the command")
        .copied_label("Copied")
        .help(format!("Copy: {line}"))
        .copied_help("Copied")
        .bind(&s.memory.copy, |s: &mut State| &mut s.memory.copy)
        .build(&t.kit())
        .key("memory/copy")
}

fn actions(t: &Tokens, s: &State, e: Entry<'_>) -> El {
    let id = e.row.id.clone();
    let mut buttons = row()
        .key("memory/actions")
        .w_full()
        .gap(space::S)
        .center_y()
        .child(copy_button(t, s, e.row, e.phase))
        .child(el().grow(1.0));
    if let Some(edit) = &s.memory.edit
        && edit.id == id
    {
        let blank = edit.text.text.trim().is_empty();
        let mut keep = screen_primary(t, "memory/edit/keep", "Keep rule").writes();
        if blank {
            keep = keep.because("A rule needs some text.");
        }
        let mut keep = keep.build();
        if !blank {
            keep = keep.on_press(|s: &mut State| s.keep_edit());
        }
        return buttons
            .child(
                Button::new(t, "memory/edit/cancel", "Cancel", Tier::Quiet)
                    .build()
                    .on_press(|s: &mut State| s.cancel_edit()),
            )
            .child(keep);
    }
    match e.phase {
        Phase::Waiting => {
            let (edit_id, dismiss_id, keep_id) = (id.clone(), id.clone(), id);
            buttons = buttons
                .child(
                    Button::new(t, "memory/edit", "Edit and keep", Tier::Secondary)
                        .writes()
                        .build()
                        .on_press(move |s: &mut State| s.start_edit(&edit_id)),
                )
                .child(
                    Dismiss::new(t, "memory/dismiss", "Dismiss (D)")
                        .writes()
                        .build()
                        .on_press(move |s: &mut State| s.dismiss_rule(&dismiss_id)),
                )
                .child(
                    screen_primary(t, "memory/keep", "Keep")
                        .tip("Keep (K)")
                        .writes()
                        .build()
                        .on_press(move |s: &mut State| s.keep_rule(&keep_id)),
                );
        }
        Phase::InUse => {
            buttons = buttons.child(
                Button::new(t, "memory/undo", "Undo", Tier::Secondary)
                    .tip("Take this rule back (U)")
                    .writes()
                    .build()
                    .on_press(move |s: &mut State| s.undo_rule(&id)),
            );
        }
        Phase::Retired => {}
    }
    buttons
}

pub fn detail_body(t: &Tokens, s: &State, o: &Overview, e: Entry<'_>) -> El {
    let r = e.row;
    let title = if r.title.trim().is_empty() {
        r.heading_and_rest(90).0
    } else {
        r.title.trim().to_owned()
    };
    let editing = s
        .memory
        .edit
        .as_ref()
        .filter(|edit| edit.id == r.id && e.phase == Phase::Waiting);
    let mut body = col()
        .key("memory/detail/body")
        .w_full()
        .gap(space::M)
        .child(markers(t, o, e))
        .child(
            text(title.clone())
                .key("memory/detail/title")
                .font(ty::ITEM)
                .color(t.text)
                .w_full()
                .wrap()
                .role("heading")
                .level(2),
        );
    if let Some(edit) = editing {
        body = body.child(editor(t, edit));
    } else if r.rule.trim() != title {
        body = body.child(
            text(r.rule.trim().to_owned())
                .key("memory/detail/rule")
                .font(ty::BODY)
                .color(t.muted)
                .w_full()
                .wrap(),
        );
    }
    if let Some(words) = memory::reach_words(r) {
        body = body.child(fact(t, "memory/reach", "Reaches", words));
    }
    if !r.origin.is_empty() {
        body = body.child(fact(t, "memory/from", "From", r.origin.clone()));
    }
    body = body.child(fact(
        t,
        "memory/seen",
        "Seen in",
        format!(
            "{} session{}",
            r.sessions,
            if r.sessions == 1 { "" } else { "s" }
        ),
    ));
    if e.phase == Phase::Waiting {
        if let Some(why) = &r.why {
            body = body.child(fact(t, "memory/why", "Why it waited", why.clone()));
        }
        if let Some(note) = r.note_name() {
            body = body.child(fact(t, "memory/note", "Goes into", format!("{note} note")));
        }
    }
    body.child(evidence(t, r)).child(history_block(t, r))
}

fn detail_tile(t: &Tokens, s: &State, o: &Overview, current: Option<Entry<'_>>, width: f32) -> El {
    let tile = console::panel(t)
        .key("tile/memory/detail")
        .w(width)
        .h_full()
        .gap(space::M);
    let Some(e) = current else {
        return tile.child(state::block(
            t,
            "memory/detail/empty",
            EmptyKind::NoResults,
            None,
            "No rule selected",
            None,
            None,
            BlockSize::Compact,
        ));
    };
    tile.child(
        col()
            .key("memory/detail/scroll")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec::default())
            .scroll_edge_fade(space::SCROLL_FADE)
            .child(detail_body(t, s, o, e)),
    )
    .child(actions(t, s, e))
}

pub fn sheet(t: &Tokens, s: &State, trigger: &str, layer: &mut Vec<El>) {
    let Some(o) = s.overview() else { return };
    let entries = visible(&o.rules, &s.memory);
    let current = memory::chosen(&entries, &s.memory);
    let body = match current {
        Some(e) => col()
            .key("memory/sheet")
            .w_full()
            .gap(space::M)
            .child(
                col()
                    .key("memory/sheet/scroll")
                    .w_full()
                    .h(SHEET_SCROLL_H)
                    .scroll(ScrollSpec::default())
                    .scroll_edge_fade(space::SCROLL_FADE)
                    .child(detail_body(t, s, o, e)),
            )
            .child(actions(t, s, e)),
        None => state::block(
            t,
            "memory/sheet/empty",
            EmptyKind::Cleared,
            None,
            "No rule selected",
            None,
            None,
            BlockSize::Compact,
        ),
    };
    let done = Button::new(t, "memory/done", "Done", Tier::Quiet)
        .compact()
        .build()
        .on_press(|s: &mut State| s.close_action_sheet());
    console::Modal::new("memory-rule", "Rule", body)
        .title("Rule")
        .title_end(done)
        .width(SHEET_W)
        .height(ModalHeight::Fixed(SHEET_H))
        .over(crate::ui::toast::above_sheet(t, s, SHEET_H))
        .focus_return(trigger.to_owned())
        .build(t, layer, |s: &mut State| s.close_action_sheet());
}

fn skeleton(t: &Tokens, show: bool, lay: Layout) -> El {
    let kit = t.kit();
    let bar = |w: f32, h: f32| console::skeleton_bar(t, &kit, w, h);
    let mut filters = console::panel(t).w(FILTERS_W).h_full().gap(space::M);
    let mut list = console::panel(t)
        .key("memory/loading")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .gap(space::M);
    let mut detail = console::panel(t).w(DETAIL_W).h_full().gap(space::M);
    if show {
        filters = filters
            .child(bar(60.0, 12.0))
            .child(bar(FILTERS_W - 2.0 * space::L, OPTION_H))
            .child(bar(FILTERS_W - 2.0 * space::L, OPTION_H));
        list = list
            .child(bar(90.0, 12.0))
            .child(bar(320.0, FIELD_H))
            .child(bar(420.0, ROW_H))
            .child(bar(380.0, ROW_H))
            .child(bar(400.0, ROW_H));
        detail = detail
            .child(bar(140.0, 20.0))
            .child(bar(DETAIL_W - 2.0 * space::L, 120.0));
    }
    let mut out = row().key("memory/skeleton").w_full().h_full().gap(space::L);
    if lay == Layout::Wide {
        out = out.child(filters);
    }
    out = out.child(list);
    if lay != Layout::Narrow {
        out = out.child(detail);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_layout_follows_the_width_the_body_has() {
        assert_eq!(layout(1100.0), Layout::Wide);
        assert_eq!(layout(900.0), Layout::Wide);
        assert_eq!(layout(812.0), Layout::Beside);
        assert_eq!(layout(640.0), Layout::Beside);
        assert_eq!(layout(592.0), Layout::Narrow);
    }
}
