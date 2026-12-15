use std::time::Instant;

use cyber_core::changes::Waiting;
use cyber_core::usage::local_offset_at;
use rune::{Curve, Easing, El, ScrollSpec, col, el, row, text};
use time::macros::format_description;
use time::{Date, OffsetDateTime};

use crate::State;
use crate::activity::{self, Activity, Day, Filter, KEEP_DAYS, Kind, MORE_DAYS, Row, Who, days};
use crate::data::Tone;
use crate::home::copier;
use crate::memory_view::capsule;
use crate::tokens::{Tokens, motion, space};
use crate::ui::button::{Button, Tier, icon_button_of, reduced_motion, screen_primary};
use crate::ui::console;
use crate::ui::error::{ActionKind, failure_action};
use crate::ui::icons::{Icon, icon};
use crate::ui::state::{self, BlockSize, EmptyKind, Preview};
use crate::ui::ty;

const ROW_GAP: f32 = space::M;
const DAY_W: f32 = 96.0;

pub fn screen(t: &Tokens, s: &State) -> El {
    state::view(
        t,
        "activity",
        &s.data,
        Instant::now(),
        || skeleton(t, s.skeleton),
        |_| el(),
        failure_action(t, "activity/failure"),
        |d| loaded(t, s, &d.activity),
    )
}

fn loaded(t: &Tokens, s: &State, a: &Activity) -> El {
    let v = &s.activity_view;
    let c = a.shown(v.days);
    let by_day = days(&c, v.filter, v.who);
    let waiting = activity::waiting(&c, v.filter);
    let sources = activity::from_sources(&c, v.filter);
    let rows: usize = by_day.iter().map(|d| d.rows.len()).sum();
    let shown = rows + waiting.len();
    let body = if shown == 0 && sources.is_none() {
        empty_block(t, s, a)
    } else {
        list(t, s, a, &by_day, waiting, sources)
    };
    let tile = console::panel(t)
        .key("tile/activity")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(space::M)
        .child(console::panel_title(
            t,
            &title_words(s, rows, waiting.len()),
            None,
        ))
        .child(filters(t, s, &c))
        .child(body);
    let out = col().key("activity").w_full().h_full().gap(space::M);
    match &a.health_line {
        Some(line) => out
            .child(state::notice(t, "activity/health", Tone::Warn, line, None))
            .child(tile),
        None => out.child(tile),
    }
}

fn title_words(s: &State, changes: usize, waiting: usize) -> String {
    let v = &s.activity_view;
    if v.filter == Filter::Waiting {
        return format!("{waiting} waiting");
    }
    let said = format!(
        "{changes} change{} in {} days",
        if changes == 1 { "" } else { "s" },
        v.days
    );
    if waiting == 0 {
        said
    } else {
        format!("{said}, {waiting} waiting")
    }
}

fn filters(t: &Tokens, s: &State, c: &cyber_core::changes::Changes) -> El {
    let v = &s.activity_view;
    let mut kinds = row()
        .key("activity/filters")
        .role("radio-group")
        .label("Show")
        .focus_group()
        .w_full()
        .gap(space::S)
        .flex_wrap();
    for f in Filter::ALL {
        let n = f.count(c);
        if n == 0 && f != Filter::All && v.filter != f {
            continue;
        }
        kinds = kinds.child(capsule(
            t,
            format!("activity/filter/{}", f.key()),
            &format!("{} {n}", f.label()),
            v.filter == f,
            move |s: &mut State| s.choose_filter(f),
        ));
    }
    let mut out = col()
        .key("activity/filter-row")
        .w_full()
        .gap(space::S)
        .child(kinds);
    if v.filter == Filter::Kept && Filter::Kept.count(c) > 0 {
        let mut who = row()
            .key("activity/who")
            .role("radio-group")
            .label("Kept by")
            .focus_group()
            .w_full()
            .gap(space::S)
            .flex_wrap();
        for w in Who::ALL {
            let n = if w == Who::Anyone {
                Filter::Kept.count(c)
            } else {
                w.count(c)
            };
            if n == 0 && w != Who::Anyone && v.who != w {
                continue;
            }
            who = who.child(capsule(
                t,
                format!("activity/who/{}", w.key()),
                &format!("{} {n}", w.label()),
                v.who == w,
                move |s: &mut State| s.choose_who(w),
            ));
        }
        out = out.child(who);
    }
    out
}

fn list(
    t: &Tokens,
    s: &State,
    a: &Activity,
    by_day: &[Day],
    waiting: &[Waiting],
    sources: Option<usize>,
) -> El {
    let v = &s.activity_view;
    let mut body = col().key("activity/list").w_full().gap(space::M);
    for day in by_day {
        body = body.child(day_block(t, s, a.today, day));
    }
    if !waiting.is_empty() || sources.is_some() {
        body = body.child(waiting_block(t, s, waiting, sources));
    }
    if v.days < KEEP_DAYS && a.older(v.days) && v.filter != Filter::Waiting {
        body = body.child(more_button(t));
    }
    col()
        .key("activity/scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .scroll_edge_fade(space::SCROLL_FADE)
        .child(body)
}

fn more_button(t: &Tokens) -> El {
    row().w_full().child(
        Button::new(
            t,
            "activity/more",
            format!("Show {MORE_DAYS} more days"),
            Tier::Secondary,
        )
        .build()
        .on_press(|s: &mut State| s.show_more_days()),
    )
}

fn heading(t: &Tokens, key: String, words: String) -> El {
    text(words.clone())
        .key(key)
        .font(ty::SECTION)
        .color(t.muted)
        .role("heading")
        .level(3)
        .label(words)
}

fn day_words(day: Date, today: Date) -> String {
    if day == today {
        return "Today".to_owned();
    }
    if day.next_day() == Some(today) {
        return "Yesterday".to_owned();
    }
    day.format(format_description!(
        "[weekday repr:short] [day padding:none] [month repr:short]"
    ))
    .unwrap_or_else(|_| day.to_string())
}

fn clock(at: OffsetDateTime) -> String {
    at.to_offset(local_offset_at(at))
        .format(format_description!("[hour]:[minute]"))
        .unwrap_or_default()
}

fn day_block(t: &Tokens, s: &State, today: Date, day: &Day) -> El {
    let open = s.activity_view.is_open(day.date);
    let mut out = col()
        .key(format!("activity/day/{}", day.date))
        .w_full()
        .gap(space::SNUG)
        .child(day_head(t, today, day, open));
    if open {
        let mut list = col()
            .key(format!("activity/day/{}/rows", day.date))
            .role("list")
            .label(format!("Changes, {}", day_words(day.date, today)))
            .w_full()
            .gap(space::TIGHT);
        for r in &day.rows {
            list = list.child(change_row(t, s, r));
        }
        out = out.child(list);
    }
    out
}

fn day_head(t: &Tokens, today: Date, day: &Day, open: bool) -> El {
    let when = day_words(day.date, today);
    let summary = day.summary();
    let turn = if open {
        std::f32::consts::FRAC_PI_2
    } else {
        0.0
    };
    let speed = if reduced_motion() {
        0.0
    } else if open {
        motion::SHEET_IN
    } else {
        motion::SHEET_OUT
    };
    let date = day.date;
    let head = row()
        .key(format!("activity/day/{}/toggle", day.date))
        .role("button")
        .label(format!(
            "{when}. {summary}. {} the changes",
            if open { "Hide" } else { "Show" }
        ))
        .expanded(open)
        .w_full()
        .gap(ROW_GAP)
        .center_y()
        .px(space::M)
        .py(space::S)
        .radius(space::CORNER)
        .continuous_corners()
        .border(space::HAIRLINE, t.edge)
        .child(
            text(when)
                .key(format!("activity/day/{}/title", day.date))
                .font(ty::ROW)
                .color(t.text)
                .w(DAY_W)
                .a11y_hidden(),
        )
        .child(
            text(summary)
                .font(ty::READING)
                .color(t.muted)
                .truncate()
                .grow(1.0)
                .min_w(0.0)
                .a11y_hidden(),
        )
        .child(
            icon(Icon::Chevron, t.muted, space::CHEVRON)
                .w(space::CHEVRON)
                .h(space::CHEVRON)
                .rotate(turn)
                .rotate_motion(Curve::tween(speed, Easing::EASE_OUT))
                .a11y_hidden(),
        )
        .hit()
        .hover_fill(t.raised)
        .press_fill(t.edge)
        .press_on_return()
        .on_press(move |s: &mut State| s.toggle_day(date));
    console::quick(console::focusable(head, t))
}

fn caption(r: &Row) -> String {
    let head = match r.by {
        Some(by) => format!("{} {by}", r.kind.words()),
        None => r.kind.words().to_owned(),
    };
    format!("{head} · {} · {}", r.scope, clock(r.at))
}

fn title_of(title: &str, rule: &str) -> String {
    let t = title.trim();
    if t.is_empty() {
        crate::actions::short(rule, 90)
    } else {
        t.to_owned()
    }
}

fn command_line(t: &Tokens, s: &State, id: &str, command: &str) -> El {
    let key = format!("activity/copy/{id}");
    let copied = s
        .copied
        .as_ref()
        .is_some_and(|(k, at)| *k == key && at.elapsed().as_secs_f64() < crate::home::COPIED_FOR);
    let button = icon_button_of(
        t,
        &key,
        "Copy the command",
        &format!("Copy: {command}"),
        if copied { Icon::Done } else { Icon::Copy },
    )
    .on_press(copier(&key, command.to_owned()));
    row()
        .w_full()
        .gap(space::S)
        .center_y()
        .child(
            text(command.to_owned())
                .key(format!("activity/command/{id}"))
                .font(ty::MONO)
                .color(t.muted)
                .truncate_middle()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(button)
}

fn row_shell(t: &Tokens, key: String, label: String) -> El {
    row()
        .key(key)
        .role("listitem")
        .label(label)
        .w_full()
        .gap(ROW_GAP)
        .px(space::M)
        .py(space::S)
        .radius(space::CORNER)
        .continuous_corners()
        .border(space::HAIRLINE, t.edge)
}

fn change_row(t: &Tokens, s: &State, r: &Row) -> El {
    let title = title_of(&r.title, &r.rule);
    let said = caption(r);
    let mut words = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(space::TIGHT)
        .child(
            text(title.clone())
                .font(ty::ROW)
                .color(t.text)
                .truncate()
                .w_full()
                .a11y_hidden(),
        )
        .child(
            text(said.clone())
                .font(ty::READING)
                .color(t.muted)
                .truncate()
                .w_full()
                .a11y_hidden(),
        );
    if let Some(reason) = &r.reason {
        words = words.child(
            text(reason.clone())
                .font(ty::BODY)
                .color(t.muted)
                .wrap()
                .w_full(),
        );
    }
    if let Some(command) = r.reverse.as_ref().filter(|_| r.kind != Kind::Kept) {
        words = words.child(command_line(t, s, &r.id, command));
    }
    let mut shell = row_shell(
        t,
        format!("activity/row/{}", r.id),
        format!("{title}. {said}"),
    )
    .child(words);
    if r.kind == Kind::Kept {
        let id = r.id.clone();
        shell = shell.child(
            Button::new(
                t,
                format!("activity/undo/{}", r.id),
                "Undo",
                Tier::Secondary,
            )
            .compact()
            .tip("Take this rule back")
            .writes()
            .build()
            .on_press(move |s: &mut State| s.undo_rule(&id)),
        );
    }
    shell
}

fn waiting_block(t: &Tokens, s: &State, waiting: &[Waiting], sources: Option<usize>) -> El {
    let mut out = col()
        .key("activity/waiting")
        .w_full()
        .gap(space::SNUG)
        .child(heading(
            t,
            "activity/waiting/title".to_owned(),
            "Waiting for you".to_owned(),
        ));
    let mut list = col()
        .key("activity/waiting/rows")
        .role("list")
        .label("Waiting for you")
        .w_full()
        .gap(space::TIGHT);
    for w in waiting {
        list = list.child(waiting_row(t, w));
    }
    out = out.child(list);
    if let Some(n) = sources {
        out = out.child(sources_line(t, s, n));
    }
    out
}

fn waiting_row(t: &Tokens, w: &Waiting) -> El {
    let id = w.id.to_string();
    let title = title_of(&w.title, &w.rule);
    let from = if w.origin.as_deref() == Some(cyber_core::lessons::ORIGIN_REMEMBER) {
        ", from your words"
    } else {
        ""
    };
    let said = format!(
        "Waiting · seen in {} session{}{from}",
        w.sessions,
        if w.sessions == 1 { "" } else { "s" }
    );
    let mut words = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(space::TIGHT)
        .child(
            text(title.clone())
                .font(ty::ROW)
                .color(t.text)
                .truncate()
                .w_full()
                .a11y_hidden(),
        )
        .child(
            text(said.clone())
                .font(ty::READING)
                .color(t.muted)
                .truncate()
                .w_full()
                .a11y_hidden(),
        );
    if let Some(reason) = &w.reason {
        words = words.child(
            text(format!("Waiting because: {reason}"))
                .font(ty::BODY)
                .color(t.muted)
                .wrap()
                .w_full(),
        );
    }
    let open = id.clone();
    row_shell(
        t,
        format!("activity/waiting/{id}"),
        format!("{title}. {said}"),
    )
    .child(words)
    .child(
        Button::new(
            t,
            format!("activity/review/{id}"),
            "Review",
            Tier::Secondary,
        )
        .compact()
        .build()
        .on_press(move |s: &mut State| s.open_rule(&open)),
    )
}

fn sources_line(t: &Tokens, s: &State, n: usize) -> El {
    let command = "cyber lessons retire-sources";
    col()
        .key("activity/sources")
        .w_full()
        .gap(space::TIGHT)
        .py(space::S)
        .child(
            text(format!("{n} more waiting from instruction files."))
                .font(ty::BODY)
                .color(t.muted)
                .wrap()
                .w_full(),
        )
        .child(command_line(t, s, "sources", command))
}

fn empty_block(t: &Tokens, s: &State, a: &Activity) -> El {
    let v = &s.activity_view;
    let nothing_at_all = a.changes.change_count() == 0
        && a.changes.waiting.is_empty()
        && a.changes.from_sources == 0;
    let (kind, headline, sentence, action): (EmptyKind, String, Option<String>, Option<El>) =
        if nothing_at_all {
            let run = screen_primary(t, "activity/empty/run", "Run now")
                .writes()
                .build()
                .on_press(|s: &mut State, tx: &mut rune::Tx| s.run_action(ActionKind::RunNow, tx));
            (
                EmptyKind::FirstUse,
                "Changes appear here".to_owned(),
                Some("Cyber lists each rule it keeps, undoes or retires.".to_owned()),
                Some(run),
            )
        } else if v.filter == Filter::Waiting {
            (
                EmptyKind::Cleared,
                "No rules wait for you".to_owned(),
                Some("New rules appear here after a run.".to_owned()),
                None,
            )
        } else if v.filter != Filter::All {
            let headline = match (v.filter, v.who) {
                (Filter::Kept, Who::You) => "No rules kept by you".to_owned(),
                (Filter::Kept, Who::Agent) => "No rules kept by an agent".to_owned(),
                (Filter::Kept, Who::Auto) => "No rules kept automatically".to_owned(),
                (f, _) => format!("No {} rules", f.label().to_lowercase()),
            };
            let all = Button::new(t, "activity/empty/all", "Show all", Tier::Secondary)
                .build()
                .on_press(|s: &mut State| s.choose_filter(Filter::All));
            (
                EmptyKind::NoResults,
                headline,
                Some(format!("None in the last {} days.", v.days)),
                Some(all),
            )
        } else {
            let more = (v.days < KEEP_DAYS && a.older(v.days)).then(|| {
                Button::new(
                    t,
                    "activity/empty/more",
                    format!("Show {MORE_DAYS} more days"),
                    Tier::Secondary,
                )
                .build()
                .on_press(|s: &mut State| s.show_more_days())
            });
            (
                EmptyKind::Cleared,
                format!("No changes in {} days", v.days),
                None,
                more,
            )
        };
    let picture = (kind != EmptyKind::NoResults).then_some(Preview::Rows(3));
    state::block(
        t,
        "activity/empty",
        kind,
        picture,
        &headline,
        sentence.as_deref(),
        action,
        BlockSize::Full,
    )
}

fn skeleton(t: &Tokens, show: bool) -> El {
    let kit = t.kit();
    let bar = |w: f32, h: f32| console::skeleton_bar(t, &kit, w, h);
    let mut tile = console::panel(t)
        .key("activity/loading")
        .w_full()
        .h_full()
        .gap(space::M);
    if show {
        tile = tile
            .child(bar(120.0, 12.0))
            .child(bar(320.0, space::CONTROL))
            .child(bar(80.0, 12.0))
            .child(bar(480.0, space::ROW_TALL))
            .child(bar(440.0, space::ROW_TALL))
            .child(bar(460.0, space::ROW_TALL));
    }
    row().key("activity/skeleton").w_full().h_full().child(tile)
}
