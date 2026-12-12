use rune::{El, ScrollSpec, col, el, row, text};

use crate::State;
use crate::tokens::{Tokens, space};
use crate::ui::button::{Button, Size, Switch, Tier, icon_button_of, switch};
use crate::ui::error::{AppError, ErrorCode, Tone, presentation};
use crate::ui::icons::Icon;
use crate::ui::rows::{Cell, SettingsRow, TableRow, button_width, group, table};
use crate::ui::state::{BlockSize, EmptyKind, Preview, block, error_block, notice};
use crate::ui::toast::{Toast, Undo};
use crate::ui::ty;

pub fn raise_toasts(s: &mut State) {
    let entry = Undo::sheet(|_: &mut State| {});
    s.toast(
        Toast::undo("Moved craft to ops", entry).detail("New sessions in borrro start with craft."),
    );
    s.toast(Toast::failure(
        AppError::new(
            ErrorCode::WriteFailed,
            "cyber config set auto_keep on: exit 1",
        ),
        None,
    ));
}

fn heading(t: &Tokens, words: &str) -> El {
    text(words.to_owned())
        .font(ty::HEADING)
        .color(t.text)
        .a11y_hidden()
}

fn section(t: &Tokens, title: &str, body: El) -> El {
    col()
        .w_full()
        .gap(space::M)
        .child(heading(t, title))
        .child(el().w_full().h(space::HAIRLINE).fill(t.edge).a11y_hidden())
        .child(body)
}

fn tier_button<'a>(t: &'a Tokens, key: String, name: &str, tier: Option<Tier>) -> Button<'a> {
    match tier {
        Some(tier) => Button::new(t, key, name, tier),
        None => crate::ui::button::screen_primary(t, &key, name),
    }
}

fn tiers(t: &Tokens) -> El {
    let mut out = col().gap(space::M);
    for (tier, name) in [
        (None, "Run now"),
        (Some(Tier::Secondary), "Run checks"),
        (Some(Tier::Quiet), "Details"),
        (Some(Tier::Destructive), "Dismiss all"),
    ] {
        let k = format!("parts/{name}");
        out = out.child(
            row()
                .gap(space::M)
                .center_y()
                .child(tier_button(t, format!("{k}/ready"), name, tier).build())
                .child(
                    tier_button(t, format!("{k}/compact"), name, tier)
                        .compact()
                        .build(),
                )
                .child(
                    tier_button(t, format!("{k}/running"), name, tier)
                        .running(true)
                        .still()
                        .build(),
                )
                .child(
                    tier_button(t, format!("{k}/disabled"), name, tier)
                        .because("The limit resets at 05:00.")
                        .build(),
                ),
        );
    }
    out.child(
        row()
            .gap(space::S)
            .center_y()
            .child(icon_button_of(
                t,
                "parts/search",
                "Search",
                "Search ⌘K",
                Icon::Search,
            ))
            .child(icon_button_of(
                t,
                "parts/plus",
                "Zoom map in",
                "Zoom the map in",
                Icon::Plus,
            ))
            .child(icon_button_of(
                t,
                "parts/minus",
                "Zoom map out",
                "Zoom the map out",
                Icon::Minus,
            ))
            .child(icon_button_of(
                t,
                "parts/fit",
                "Fit",
                "Fit the map",
                Icon::Fit,
            )),
    )
}

fn switches(t: &Tokens) -> El {
    let on = Switch::new(true);
    let off = Switch::new(false);
    let mut running = Switch::new(false);
    running.press();
    row()
        .gap(space::XL)
        .child(switch(t, "parts/sw-on", "On", &on, true, true))
        .child(switch(t, "parts/sw-off", "Off", &off, true, true))
        .child(switch(
            t,
            "parts/sw-running",
            "Running",
            &running,
            true,
            true,
        ))
}

fn state_cell(t: &Tokens, e: El) -> El {
    col()
        .w(space::PARTS_CELL.0)
        .h(space::PARTS_CELL.1)
        .radius(space::CORNER_PANEL)
        .continuous_corners()
        .fill(t.frame)
        .border(1.0, t.edge)
        .child(e)
}

fn blocks(t: &Tokens) -> El {
    let ask =
        |k: &str, l: &str| Button::new(t, format!("parts/block/{k}"), l, Tier::Secondary).build();
    let cells = [
        (
            "first",
            EmptyKind::FirstUse,
            Preview::Blocks,
            "Your repositories appear here",
            Some("Each block is a repository your agents work in."),
            Some(ask("first", "Set up hooks")),
        ),
        (
            "cleared",
            EmptyKind::Cleared,
            Preview::Rows(3),
            "No rules wait here",
            None,
            None,
        ),
        (
            "none",
            EmptyKind::NoResults,
            Preview::Results,
            "No matches for hook",
            Some("Try fewer words."),
            Some(ask("none", "Search all time")),
        ),
        (
            "waiting",
            EmptyKind::Waiting,
            Preview::Chips,
            "Waiting for the first run",
            Some("Chips appear after one."),
            None,
        ),
        (
            "denied",
            EmptyKind::NotAllowed,
            Preview::Sheet,
            "Only you can change this",
            None,
            None,
        ),
    ];
    let mut cards: Vec<El> = Vec::new();
    for (k, kind, pic, head, sentence, action) in cells {
        cards.push(state_cell(
            t,
            block(
                t,
                &format!("parts/state/{k}"),
                kind,
                Some(pic),
                head,
                sentence,
                action,
                BlockSize::Full,
            ),
        ));
    }
    let p = presentation(&AppError::new(
        ErrorCode::IndexUnreadable,
        "database is locked",
    ));
    let run = crate::ui::button::screen_primary(t, "parts/state/err-act", "Run checks").build();
    cards.push(state_cell(
        t,
        error_block(t, "parts/state/error", &p, Some(run), BlockSize::Full),
    ));
    let compact = col()
        .w_full()
        .child(block(
            t,
            "parts/state/compact",
            EmptyKind::Cleared,
            None,
            "No rules wait here",
            None,
            None,
            BlockSize::Compact,
        ))
        .child(block(
            t,
            "parts/state/compact-first",
            EmptyKind::FirstUse,
            None,
            "No chips yet",
            None,
            Some(
                Button::new(t, "parts/state/new-chip", "New chip", Tier::Quiet)
                    .compact()
                    .build(),
            ),
            BlockSize::Compact,
        ));
    let mut grid = col().gap(space::M);
    while !cards.is_empty() {
        let rest = cards.split_off(cards.len().min(2));
        let line = std::mem::replace(&mut cards, rest);
        grid = grid.child(row().gap(space::M).children(line));
    }
    grid.child(compact)
}

fn notices(t: &Tokens) -> El {
    let try_again = Button::new(t, "parts/notice/act", "Try again", Tier::Quiet)
        .compact()
        .build();
    col()
        .gap(space::S)
        .child(notice(
            t,
            "parts/notice/warn",
            Tone::Warn,
            "Showing what was read at 21:04. The next read didn't finish.",
            Some(try_again),
        ))
        .child(notice(
            t,
            "parts/notice/bad",
            Tone::Bad,
            "The index can't be read, so these numbers may be old.",
            None,
        ))
}

fn settings(t: &Tokens) -> El {
    let w = button_width("RUN CHECKS", Size::Compact);
    group(
        t,
        "parts/group",
        "Learning",
        vec![
            SettingsRow::new("parts/r1", "Auto-keep rules")
                .secondary("Keeps a rule that passes every check.")
                .control(
                    switch(
                        t,
                        "parts/r1/sw",
                        "Auto-keep",
                        &Switch::new(true),
                        true,
                        true,
                    ),
                    w,
                ),
            SettingsRow::new("parts/r2", "Nightly run").value("22:00"),
            SettingsRow::new("parts/r3", "Diagnostics").control(
                Button::new(t, "parts/r3/b", "Run checks", Tier::Secondary)
                    .compact()
                    .build(),
                w,
            ),
        ],
        Some("Changes apply at once."),
    )
}

fn tables(t: &Tokens) -> El {
    let open = |k: &str| {
        Button::new(t, format!("parts/t/{k}"), "Open", Tier::Quiet)
            .compact()
            .build()
    };
    table(
        t,
        "parts/table",
        &["Name", "Folder", "Size"],
        &[110.0, 0.0, 60.0],
        &[2],
        vec![
            TableRow::new(
                "parts/t1",
                vec![
                    Cell::name("Claude Code"),
                    Cell::path("/Users/me/.claude/projects/-Users-me-Code-hippo/memory"),
                    Cell::size(23_433),
                ],
            )
            .on_press(|_: &mut State| {})
            .actions(vec![open("1")]),
            TableRow::new(
                "parts/t2",
                vec![
                    Cell::name("Codex"),
                    Cell::path("/Users/me/.codex"),
                    Cell::size(1_400_000),
                ],
            )
            .on_press(|_: &mut State| {})
            .selected(true)
            .actions(vec![open("2")]),
        ],
    )
}

pub fn screen(t: &Tokens, _s: &State) -> El {
    let left = col()
        .gap(space::XL)
        .w(space::PARTS_COLUMN)
        .child(section(t, "Buttons", tiers(t)))
        .child(section(t, "Switches", switches(t)))
        .child(section(t, "Notices", notices(t)))
        .child(section(t, "Settings group", settings(t)))
        .child(section(t, "Table", tables(t)));
    let right = col()
        .gap(space::XL)
        .grow(1.0)
        .child(section(t, "States", blocks(t)));
    col()
        .key("parts")
        .w_full()
        .h_full()
        .scroll(ScrollSpec::default())
        .child(
            row()
                .padding(space::PAGE)
                .gap(space::XL)
                .child(left)
                .child(right),
        )
}
