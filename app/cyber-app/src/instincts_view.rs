use crate::ui::error::Tone;
use std::path::Path;

use rune::{El, col, row, text, text_input};

use crate::State;
use crate::instincts::{Control, SkillRow, holdout_command};
use crate::loadout::{ChipRow, LoadoutData, default_words};
use crate::loadout_view::{mark_of, words_of};
use crate::settings::SettingsData;
use crate::settings_view::input_box;
use crate::shell::Section;
use crate::tokens::{Tokens, space};
use crate::ui::button::{Button, Size, Tier};
use crate::ui::console::Label;
use crate::ui::error::{AppError, ErrorCode, field_error};
use crate::ui::rows::{
    Cell, SettingsRow, TableRow, button_width, group, needs_filter, table, trailing_width,
};
use crate::ui::state::{self, BlockSize, EmptyKind, Preview, notice};
use crate::ui::toast::Toast;
use crate::ui::{skill_switch, ty};

fn page() -> El {
    col().key("instincts").w_full().gap(space::XL)
}

pub fn pane(t: &Tokens, s: &State, d: &SettingsData) -> El {
    let loadout = s.home_data().map(|h| &h.loadout);
    page()
        .child(instructions(t, d))
        .child(chips(t, d, loadout))
        .child(skills(t, s, d))
}

fn boxed(t: &Tokens, block: El) -> El {
    col()
        .w_full()
        .py(space::L)
        .radius(space::CORNER_PANEL)
        .continuous_corners()
        .fill(crate::ui::rows::box_fill(t))
        .border(space::HAIRLINE, t.edge)
        .child(block)
}

fn heading(t: &Tokens, key: &str, title: &str) -> El {
    group(t, key, title, Vec::new(), None)
}

fn open_failure(s: &mut State, what: &str, detail: String) {
    let error = AppError::new(
        ErrorCode::CommandFailed {
            args: what.to_owned(),
            code: None,
        },
        detail,
    );
    s.toast(Toast::failure(error, None));
}

fn open_base(s: &mut State, target: &Path) {
    match crate::instincts::openable(target) {
        Some(path) => {
            if let Err(e) = rune::open_path(&path) {
                open_failure(s, "open file", e.to_string());
            }
        }
        None => open_failure(
            s,
            "open file",
            format!("{} is not a Markdown file.", target.display()),
        ),
    }
}

fn instructions(t: &Tokens, d: &SettingsData) -> El {
    let key = "instincts/base";
    let title = "Instructions every session gets";
    if d.instincts.bases.is_empty() {
        return col()
            .key("instincts/instructions")
            .w_full()
            .gap(space::S)
            .child(heading(t, key, title))
            .child(boxed(
                t,
                state::block(
                    t,
                    "instincts/base/empty",
                    EmptyKind::Waiting,
                    None,
                    "Instruction files appear here",
                    Some("An agent's own file, like CLAUDE.md, shows here."),
                    None,
                    BlockSize::Compact,
                ),
            ));
    }
    let rows = d
        .instincts
        .bases
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let size = b.size.map_or_else(|| Cell::number("None"), Cell::size);
            let mut r = TableRow::new(
                format!("instincts/base/{i}"),
                vec![
                    Cell::path(b.shown.clone()),
                    Cell::name(b.name.clone()),
                    size,
                ],
            );
            if let Some(target) = b.open.clone() {
                r = r
                    .on_press(move |s: &mut State| open_base(s, &target))
                    .external();
            }
            r
        })
        .collect();
    col()
        .key("instincts/instructions")
        .w_full()
        .gap(space::S)
        .child(heading(t, key, title))
        .child(table(
            t,
            "instincts/base/table",
            &["File", "Agent", "Size"],
            crate::settings_view::widths(&[0.0, 206.0, 96.0], &[0.0, 154.0, 76.0]),
            &[2],
            rows,
        ))
}

fn open_loadout(t: &Tokens, key: &str) -> El {
    Button::new(t, key, "Open Chips", Tier::Secondary)
        .build()
        .on_press(|s: &mut State| s.section = Section::Loadout)
}

fn chips(t: &Tokens, d: &SettingsData, loadout: Option<&Result<LoadoutData, AppError>>) -> El {
    let title = "Chips";
    let out = col().key("instincts/chips").w_full().gap(space::S);
    let data = match loadout {
        Some(Ok(l)) => l,
        Some(Err(e)) => {
            let p = crate::ui::error::presentation(e);
            return out
                .child(heading(t, "instincts/chips/title", title))
                .child(boxed(
                    t,
                    state::error_block(t, "instincts/chips/error", &p, None, BlockSize::Compact),
                ));
        }
        None => return out,
    };
    if !data.on || data.chips.is_empty() {
        let (headline, sentence) = if data.on {
            (
                "Your chips appear here",
                "A chip holds the instructions for one kind of work.",
            )
        } else {
            (
                "Chips are off",
                "Turn them on in Chips to give sessions a chip.",
            )
        };
        return out
            .child(heading(t, "instincts/chips/title", title))
            .child(boxed(
                t,
                state::block(
                    t,
                    "instincts/chips/empty",
                    EmptyKind::FirstUse,
                    Some(Preview::Chips),
                    headline,
                    Some(sentence),
                    Some(open_loadout(t, "instincts/chips/open")),
                    BlockSize::Compact,
                ),
            ));
    }
    let rows = data.chips.iter().map(chip_row).collect();
    let mut out = col().key("instincts/chips").w_full().gap(space::XL).child(
        col()
            .w_full()
            .gap(space::S)
            .child(heading(t, "instincts/chips/title", title))
            .child(table(
                t,
                "instincts/chips/table",
                &["Chip", "About", "Size"],
                crate::settings_view::widths(&[162.0, 0.0, 96.0], &[130.0, 0.0, 76.0]),
                &[2],
                rows,
            )),
    );
    out = out.child(holdout(t, d));
    let broken = broken_defaults(d);
    if !broken.is_empty() {
        out = out.child(group(
            t,
            "instincts/defaults",
            "Defaults to fix",
            broken,
            None,
        ));
    }
    out
}

fn chip_row(c: &ChipRow) -> TableRow {
    let name = c.name.clone();
    TableRow::new(
        format!("instincts/chip/{}", c.name),
        vec![
            Cell::chip(c.name.clone(), c.letter, mark_of(&c.state)),
            Cell::plain(about(c)),
            Cell::size(c.bytes),
        ],
    )
    .on_press(move |s: &mut State| {
        s.section = Section::Loadout;
        s.select_chip(&name);
    })
}

fn about(c: &ChipRow) -> String {
    match default_words(&c.defaults) {
        Some(words) if c.state.line().is_none() => words,
        _ => words_of(c, &c.state),
    }
}

fn holdout(t: &Tokens, d: &SettingsData) -> El {
    let h = &d.instincts.holdout;
    let under = if h.on {
        "1 default pick in 2 goes without its chip, so the Scorecard can compare."
    } else {
        "Every session with a default chip gets it."
    };
    let row = SettingsRow::new("instincts/holdout", "Compare with and without chips")
        .secondary(under)
        .value(if h.on { "On" } else { "Off" })
        .tip(holdout_command(h.on));
    group(t, "instincts/holdout/group", "Scorecard", vec![row], None)
}

fn broken_defaults(d: &SettingsData) -> Vec<SettingsRow> {
    d.instincts
        .defaults
        .iter()
        .enumerate()
        .filter_map(|(i, r)| {
            let problem = r.problem.clone()?;
            Some(
                SettingsRow::new(format!("instincts/default/{i}"), r.scope.clone())
                    .secondary(without_command(&problem))
                    .tip(problem),
            )
        })
        .collect()
}

pub fn without_command(sentence: &str) -> String {
    match sentence.rfind(" (cyber ") {
        Some(at) if sentence.trim_end_matches('.').ends_with(')') => {
            format!("{}.", sentence[..at].trim_end_matches('.'))
        }
        _ => sentence.to_owned(),
    }
}

fn filter_field(t: &Tokens, s: &State) -> El {
    input_box(
        t,
        crate::settings_view::model_w(),
        text_input(&s.skill_filter, ty::BODY)
            .key("instincts/skills/filter/input")
            .label("Filter skills")
            .color(t.text)
            .placeholder("Filter skills", t.faint)
            .single_line()
            .on_edit(|s: &mut State| &mut s.skill_filter),
    )
    .key("instincts/skills/filter")
}

fn matches(r: &SkillRow, needle: &str) -> bool {
    needle.is_empty()
        || r.name.to_lowercase().contains(needle)
        || r.description
            .as_ref()
            .is_some_and(|d| d.to_lowercase().contains(needle))
}

fn skills(t: &Tokens, s: &State, d: &SettingsData) -> El {
    let i = &d.instincts;
    let mut out = col().key("instincts/skills").w_full().gap(space::L);
    if i.skills.is_empty() {
        return out
            .gap(space::S)
            .child(heading(t, "instincts/skills/title", "Skills"))
            .child(boxed(
                t,
                state::block(
                    t,
                    "instincts/skills/empty",
                    EmptyKind::Waiting,
                    Some(Preview::Rows(2)),
                    "Skills appear here",
                    Some(
                        "A skill is a folder with a SKILL.md that an agent loads when it needs it.",
                    ),
                    None,
                    BlockSize::Compact,
                ),
            ));
    }
    if needs_filter(i.skills.len()) {
        out = out.child(filter_field(t, s));
    }
    for (n, why) in i.unusable.iter().enumerate() {
        out = out.child(notice(
            t,
            &format!("instincts/skills/unusable/{n}"),
            Tone::Warn,
            &format!("{why}. Its skills are read-only."),
            None,
        ));
    }
    for (n, line) in i.applied.iter().enumerate() {
        out = out.child(notice(
            t,
            &format!("instincts/skills/applied/{n}"),
            Tone::Warn,
            line,
            None,
        ));
    }
    let user_home = s.dirs.user_home.as_deref();
    if let Some(found) = &s.claude
        && let Some(why) = found.check.why_read_only(user_home)
    {
        let why = crate::words::plain(&why);
        out = out.child(notice(
            t,
            "instincts/skills/check",
            Tone::Warn,
            &format!("{why}. Change skills in Claude Code's own menu."),
            None,
        ));
    }
    if let Some(p) = &s.skill_problem {
        out = out.child(field_error(t, "instincts/skills/problem", p));
    }
    let needle = s.skill_filter.text.trim().to_lowercase();
    let shown: Vec<&SkillRow> = i.skills.iter().filter(|r| matches(r, &needle)).collect();
    if shown.is_empty() {
        return out.child(boxed(
            t,
            state::block(
                t,
                "instincts/skills/none",
                EmptyKind::NoResults,
                None,
                "No skill matches",
                Some("Try a word from its name or description."),
                None,
                BlockSize::Compact,
            ),
        ));
    }
    let offered = s.switch_offered();
    let mut seen: Vec<&str> = Vec::new();
    for r in &shown {
        if !seen.contains(&r.seen_by.as_str()) {
            seen.push(&r.seen_by);
        }
    }
    for who in seen {
        let rows: Vec<SettingsRow> = shown
            .iter()
            .filter(|r| r.seen_by == who)
            .map(|r| skill_row(t, s, d, r, offered))
            .collect();
        let title = format!("Skills for {who}");
        out = out.child(group(
            t,
            &format!("instincts/skills/group/{who}"),
            &title,
            rows,
            None,
        ));
    }
    let tail = match &s.claude {
        None => Some("Checking Claude Code\u{2026}".to_owned()),
        Some(f) => f.check.found(user_home),
    };
    if let Some(found) = tail {
        out = out.child(
            text(found)
                .key("instincts/skills/check/version")
                .font(ty::MONO)
                .color(t.muted),
        );
    }
    out
}

fn skill_row(t: &Tokens, s: &State, d: &SettingsData, r: &SkillRow, offered: bool) -> SettingsRow {
    let key = format!("instincts/skill/{}", r.key);
    let mut source = format!("{} \u{b7} {}", r.from, r.seen_by);
    if let Some(to) = &r.comes_from {
        source = format!("{source} \u{b7} linked to {to}");
    }
    let base = SettingsRow::new(key.clone(), r.name.clone()).one_line();
    let described = |row: SettingsRow| match &r.description {
        Some(desc) => row.secondary(desc.clone()),
        None => row.secondary(r.from.clone()),
    };
    match &r.control {
        Control::Switch { on } if offered => {
            let person = s.person.why_not_to("Changing a skill");
            let profile = r.profile.clone().unwrap_or_default();
            let mut widths = vec![space::SKILL_SWITCH];
            let mut control = row().gap(space::S).center_y();
            if d.instincts.undo_for(&profile, &r.name, *on) {
                let undo_profile = profile.clone();
                let mut undo =
                    Button::new(t, format!("{key}/undo"), Label::words("Undo"), Tier::Quiet)
                        .compact();
                if let Some(why) = &person {
                    undo = undo.because(why.clone());
                }
                let undo = undo
                    .build()
                    .label(format!("Undo the last switch of {}", r.name));
                control = control.child(if person.is_none() {
                    undo.on_press(move |s: &mut State| s.open_skill_undo_sheet(&undo_profile))
                } else {
                    undo
                });
                widths.push(button_width("Undo", Size::Compact) + space::S);
            }
            let (name, on) = (r.name.clone(), *on);
            let mut sw = skill_switch::skill_switch(
                t,
                &format!("{key}/switch"),
                &format!("{} for {}", r.name, r.seen_by),
                on,
                person.is_none(),
            );
            match person {
                Some(why) => sw = sw.help(why),
                None => {
                    sw = sw.on_press(move |s: &mut State| s.open_skill_sheet(&profile, &name, on))
                }
            }
            let width = widths.iter().sum::<f32>();
            described(base)
                .tip(source)
                .control(control.child(sw), trailing_width(&[width]))
        }
        Control::Switch { on } => described(base)
            .tip(format!(
                "{source}. Read-only until Claude Code 2.1.129 or later is found."
            ))
            .value(if *on { "On" } else { "Off" }),
        Control::Words { words, why } => {
            base.secondary(why.clone()).tip(source).value(words.clone())
        }
        Control::Plugin { command } => described(base)
            .tip(format!("{source}. In Claude Code: {command}"))
            .value("Plugin"),
        Control::ReadOnly { why } => base.secondary(why.clone()).tip(source).value("Read only"),
    }
}
