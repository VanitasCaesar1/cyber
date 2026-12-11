use rune::{El, col, row, text};

use crate::State;
use crate::loadout_edit::{Confirm, Sheet};
use crate::skill_edit;
use crate::tokens::{Tokens, space};
use crate::ui::button::{Button, Tier};
use crate::ui::console::{self, Label};
use crate::ui::error::field_error;
use crate::ui::ty;

const FIT_LINES: usize = 16;
const SHEET_W: f32 = 660.0;
const SHEET_TALL: f32 = 600.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Added,
    Removed,
    Restored,
    Context,
    Hunk,
}

impl Mark {
    pub fn gutter(self) -> &'static str {
        match self {
            Mark::Added => "+",
            Mark::Removed => "-",
            Mark::Restored => "+",
            Mark::Context | Mark::Hunk => "",
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Mark::Added => "Added",
            Mark::Removed => "Removed",
            Mark::Restored => "Restored",
            Mark::Context => "Unchanged",
            Mark::Hunk => "Position",
        }
    }
}

pub fn marked(diff: &str, plus: Mark) -> Vec<(Mark, String)> {
    let all: Vec<&str> = diff.lines().collect();
    let skip = if all.first().is_some_and(|l| l.starts_with("--- "))
        && all.get(1).is_some_and(|l| l.starts_with("+++ "))
    {
        2
    } else {
        0
    };
    all.into_iter()
        .skip(skip)
        .map(|line| match line.chars().next() {
            Some('+') => (plus, line[1..].to_owned()),
            Some('-') => (Mark::Removed, line[1..].to_owned()),
            Some('@') => (Mark::Hunk, position(line)),
            Some(' ') => (Mark::Context, line[1..].to_owned()),
            _ => (Mark::Context, line.to_owned()),
        })
        .collect()
}

fn position(header: &str) -> String {
    header
        .split_whitespace()
        .find_map(|part| part.strip_prefix('+'))
        .and_then(|new| new.split(',').next())
        .and_then(|line| line.parse::<usize>().ok())
        .map_or_else(|| header.to_owned(), |line| format!("Line {}", line.max(1)))
}

pub fn build(t: &Tokens, s: &State, layer: &mut Vec<El>) {
    if let Some(c) = &s.confirm {
        sheet(t, s, c, layer);
    }
}

fn sheet(t: &Tokens, s: &State, c: &Confirm, layer: &mut Vec<El>) {
    let (key, title, diff, back) = match &c.sheet {
        Sheet::TurnOn(_) => (
            "chips-on",
            Label::words("Turn on chips"),
            "",
            "loadout/empty/action",
        ),
        Sheet::Save(p) => (
            "chip-save",
            Label::words(if p.new_chip {
                "Save new chip "
            } else {
                "Save chip "
            })
            .then_verbatim(p.name.clone()),
            p.diff.as_str(),
            "loadout/editor/save",
        ),
        Sheet::Undo(p) => (
            "chip-undo",
            Label::words(if p.deletes {
                "Delete chip "
            } else {
                "Undo save of "
            })
            .then_verbatim(p.name.clone()),
            p.diff.as_str(),
            "loadout/editor/undo",
        ),
        Sheet::SkillSet(p) => ("skill-set", skill_edit::set_label(p), p.shown.as_str(), ""),
        Sheet::SkillUndo(p) => (
            "skill-undo",
            skill_edit::undo_label(p),
            p.shown.as_str(),
            "",
        ),
    };
    let long = diff.lines().count() > FIT_LINES;
    let name = title.name();
    let mut modal = footer(t, s, c, console::Modal::new(key, name, body(t, c)))
        .at_top()
        .title(title)
        .width(SHEET_W)
        .height(if long {
            console::ModalHeight::Fixed(SHEET_TALL)
        } else {
            console::ModalHeight::Fit
        });
    if !back.is_empty() {
        modal = modal.focus_return(back);
    }
    modal.build(t, layer, |s: &mut State| s.close_sheet());
}

fn body(t: &Tokens, c: &Confirm) -> El {
    let skill_lead;
    let (lead, notes, diff): (&str, &[String], &str) = match &c.sheet {
        Sheet::TurnOn(_) => (
            "New sessions can start with a chip you make here, and agents can ask for one by name.",
            &[],
            "",
        ),
        Sheet::Save(p) => (&p.sentence, &p.notes, &p.diff),
        Sheet::Undo(p) => (&p.sentence, &[], &p.diff),
        Sheet::SkillSet(p) => {
            skill_lead = skill_edit::set_lead(p);
            (&skill_lead, &[], &p.shown)
        }
        Sheet::SkillUndo(p) => {
            skill_lead = skill_edit::undo_lead(p);
            (&skill_lead, &[], &p.shown)
        }
    };
    let mut out = col().key("chip-sheet").w_full().gap(space::M).child(
        text(lead.to_owned())
            .key("chip-sheet/lead")
            .font(ty::BODY)
            .color(t.text)
            .wrap()
            .w_full(),
    );
    for note in notes {
        out = out.child(note_line(t, note.clone()));
    }
    match &c.sheet {
        Sheet::TurnOn(p) => {
            let more = format!("{}\ncyber chip on", p.folder.display());
            out = details(t, out, c.details, &more, "", "");
        }
        Sheet::SkillSet(p) => {
            let more = format!(
                "{}\n{}",
                skill_edit::set_detail(p, &p.file.display().to_string()),
                skill_edit::set_command(&p.name, p.value, &p.target.profile)
            );
            out = details(t, out, c.details, &more, diff, "");
        }
        Sheet::SkillUndo(p) => {
            let more = format!(
                "{}\n{}",
                skill_edit::undo_question(p),
                skill_edit::undo_command(&p.target.profile)
            );
            out = details(t, out, c.details, &more, diff, "");
        }
        Sheet::Save(_) => out = out.child(diff_block(t, diff, Mark::Added)),
        Sheet::Undo(_) => out = out.child(diff_block(t, diff, Mark::Restored)),
    }
    if let Some(p) = &c.problem {
        out = out.child(field_error(t, "chip-sheet/problem", p));
    }
    out
}

fn note_line(t: &Tokens, words: String) -> El {
    text(words).font(ty::BODY).color(t.muted).wrap().w_full()
}

fn details(t: &Tokens, out: El, open: bool, more: &str, shown: &str, skip: &str) -> El {
    let toggle = Button::new(t, "chip-sheet/details", "Details", Tier::Quiet)
        .compact()
        .flush()
        .disclosure(open)
        .build()
        .on_press(|s: &mut State| s.toggle_sheet_details());
    let mut out = out.child(row().child(toggle));
    if open {
        let lines: String = shown
            .lines()
            .filter(|l| skip.is_empty() || *l != skip)
            .chain(more.lines())
            .collect::<Vec<_>>()
            .join("\n");
        out = out.child(key_block(t, &lines));
    }
    out
}

fn key_block(t: &Tokens, lines: &str) -> El {
    let mut out = col()
        .key("chip-sheet/diff")
        .role("group")
        .label("The change")
        .w_full()
        .gap(space::XS)
        .padding(space::M)
        .radius(space::CORNER)
        .continuous_corners()
        .border(1.0, t.edge)
        .fill(t.well);
    for (i, line) in lines.lines().enumerate() {
        out = out.child(
            text(line.to_owned())
                .key(format!("chip-sheet/diff/{i}"))
                .font(ty::MONO)
                .color(if line.starts_with("skillOverrides.") {
                    t.text
                } else {
                    t.muted
                })
                .wrap()
                .w_full(),
        );
    }
    out
}

fn diff_block(t: &Tokens, diff: &str, plus: Mark) -> El {
    let lines = col()
        .key("chip-sheet/diff")
        .role("group")
        .label("Changes")
        .w_full()
        .gap(0.0)
        .padding(space::M)
        .radius(space::CORNER)
        .continuous_corners()
        .border(1.0, t.edge)
        .fill(t.well);
    let marked = marked(diff, plus);
    if marked.is_empty() {
        return lines.child(text("Nothing differs.").font(ty::MONO).color(t.muted));
    }
    let mut lines = lines;
    for (i, (mark, line)) in marked.into_iter().enumerate() {
        lines = lines.child(diff_row(t, i, mark, &line));
    }
    lines
}

fn diff_row(t: &Tokens, i: usize, mark: Mark, line: &str) -> El {
    let (ink, fill) = match mark {
        Mark::Added | Mark::Restored => (t.text, Some(t.raised)),
        Mark::Removed | Mark::Context => (t.muted, None),
        Mark::Hunk => (t.faint, None),
    };
    let shown = if line.is_empty() { " " } else { line };
    let mut r = row()
        .key(format!("chip-sheet/diff/{i}"))
        .role("group")
        .label(match mark {
            Mark::Context => line.to_owned(),
            _ => format!("{}: {line}", mark.word()),
        })
        .w_full()
        .px(space::XS)
        .gap(space::S)
        .child(
            col()
                .w(space::L)
                .child(text(mark.gutter()).font(ty::MONO).color(ink).a11y_hidden()),
        )
        .child({
            let words = text(shown.to_owned())
                .font(ty::MONO)
                .color(ink)
                .wrap()
                .grow(1.0)
                .min_w(0.0)
                .a11y_hidden();
            if mark == Mark::Removed {
                words.strike(0, shown.len(), None)
            } else {
                words
            }
        });
    if let Some(f) = fill {
        r = r.fill(f);
    }
    r
}

fn footer<'a>(t: &Tokens, s: &State, c: &Confirm, modal: console::Modal<'a>) -> console::Modal<'a> {
    let cancel = Button::new(
        t,
        "chip-sheet/cancel",
        if c.refused { "Close" } else { "Cancel" },
        Tier::Secondary,
    )
    .build()
    .on_press(|s: &mut State| s.close_sheet());
    if c.refused {
        return modal.person_only(cancel, None);
    }
    let (label, tier) = match &c.sheet {
        Sheet::TurnOn(_) => ("Turn on chips", Tier::Secondary),
        Sheet::Save(p) => (
            "Save chip",
            if p.cannot_undo.is_some() {
                Tier::Destructive
            } else {
                Tier::Secondary
            },
        ),
        Sheet::Undo(p) => (
            if p.deletes {
                "Delete chip"
            } else {
                "Undo save"
            },
            if p.deletes {
                Tier::Destructive
            } else {
                Tier::Secondary
            },
        ),
        Sheet::SkillSet(p) => (
            match p.value {
                cyber_core::skills::SkillValue::Off => "Turn off",
                cyber_core::skills::SkillValue::On => "Turn on",
            },
            Tier::Secondary,
        ),
        Sheet::SkillUndo(_) => ("Put back skill", Tier::Secondary),
    };
    let why = match &c.sheet {
        Sheet::TurnOn(_) => s.person.why_not_to("Turning on chips"),
        Sheet::SkillSet(_) | Sheet::SkillUndo(_) => s.person.why_not_to("Changing a skill"),
        _ => s.person.why_not(),
    };
    let running = matches!(c.sheet, Sheet::TurnOn(_)) && s.chips_loader.is_pending();
    let mut button = Button::new(t, "chip-sheet/confirm", label, tier).running(running);
    if let Some(why) = &why {
        button = button.because(why.clone());
    }
    let mut confirm = button.build();
    if why.is_none() && !running {
        confirm = match &c.sheet {
            Sheet::TurnOn(_) => confirm.on_press(|s: &mut State| s.confirm_turn_on()),
            Sheet::Save(_) => confirm.on_press(|s: &mut State| s.confirm_save()),
            Sheet::Undo(_) => confirm.on_press(|s: &mut State| s.confirm_undo()),
            Sheet::SkillSet(_) => confirm.on_press(|s: &mut State| s.confirm_skill_set()),
            Sheet::SkillUndo(_) => confirm.on_press(|s: &mut State| s.confirm_skill_undo()),
        };
    }
    modal.person_only(cancel, Some(confirm))
}
