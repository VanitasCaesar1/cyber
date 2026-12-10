use rune::{El, col, row, text};

use crate::State;
use crate::loadout_edit::{Confirm, Sheet};
use crate::skill_edit;
use crate::tokens::Tokens;
use crate::ui::button::Tier;
use crate::ui::console::{self, Label};
use crate::ui::ty;

const FIT_LINES: usize = 16;

pub fn build(t: &Tokens, s: &State, layer: &mut Vec<El>) {
    if let Some(c) = &s.confirm {
        sheet(t, s, c, layer);
    }
}

fn sheet(t: &Tokens, s: &State, c: &Confirm, layer: &mut Vec<El>) {
    let (key, title, diff, back) = match &c.sheet {
        Sheet::Save(p) => (
            "chip-save",
            Label::words(if p.new_chip {
                "New chip "
            } else {
                "Save chip "
            })
            .then_verbatim(p.name.clone()),
            &p.diff,
            "loadout/editor/save",
        ),
        Sheet::Undo(p) => (
            "chip-undo",
            Label::words(if p.deletes {
                "Undo: delete chip "
            } else {
                "Undo last save of "
            })
            .then_verbatim(p.name.clone()),
            &p.diff,
            "loadout/editor/undo",
        ),
        Sheet::SkillSet(p) => ("skill-set", skill_edit::set_label(p), &p.shown, ""),
        Sheet::SkillUndo(p) => ("skill-undo", skill_edit::undo_label(p), &p.shown, ""),
    };
    let long = diff.lines().count() > FIT_LINES;
    let name = title.name();
    let mut modal = footer(t, s, c, console::Modal::new(key, name, body(t, c)))
        .title(title)
        .width(660.0)
        .height(if long {
            console::ModalHeight::Fixed(600.0)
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
        Sheet::Save(p) => (&p.summary, &p.notes, &p.diff),
        Sheet::Undo(p) => (&p.question, &[], &p.diff),
        Sheet::SkillSet(p) => {
            skill_lead = skill_edit::set_lead(p);
            (&skill_lead, &[], &p.shown)
        }
        Sheet::SkillUndo(p) => {
            skill_lead = skill_edit::undo_lead(p);
            (&skill_lead, &[], &p.shown)
        }
    };
    let mut out = col().key("chip-sheet").w_full().gap(12.0).child(
        text(lead.to_owned())
            .key("chip-sheet/lead")
            .font(ty::LEAD)
            .color(t.text)
            .wrap()
            .w_full(),
    );
    for note in notes {
        out = out.child(
            text(note.clone())
                .font(ty::BODY)
                .color(t.muted)
                .wrap()
                .w_full(),
        );
    }
    match &c.sheet {
        Sheet::SkillSet(p) => {
            let sessions = skill_edit::sessions_line(&p.target.profile);
            out = out.child(note(t, sessions.clone()));
            let more = format!(
                "{}\n{}",
                skill_edit::set_detail(p, &p.file.display().to_string()),
                skill_edit::set_command(&p.name, p.value, &p.target.profile)
            );
            out = details(t, out, c.details, &more, diff, &sessions);
        }
        Sheet::SkillUndo(p) => {
            let more = skill_edit::undo_command(&p.target.profile);
            out = details(t, out, c.details, &more, diff, "");
        }
        _ => out = out.child(diff_block(t, diff)),
    }
    if let Some(p) = &c.problem {
        out = out.child(
            text(p.clone())
                .key("chip-sheet/problem")
                .role("alert")
                .font(ty::BODY)
                .color(t.bad)
                .wrap()
                .w_full(),
        );
    }
    out
}

fn note(t: &Tokens, words: String) -> El {
    text(words).font(ty::BODY).color(t.muted).wrap().w_full()
}

fn details(t: &Tokens, out: El, open: bool, more: &str, shown: &str, skip: &str) -> El {
    let toggle = crate::ui::button::Button::new(
        t,
        "chip-sheet/details",
        if open { "Hide details" } else { "Details" },
        crate::ui::button::Tier::Quiet,
    )
    .compact()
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
        .gap(3.0)
        .padding(10.0)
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

fn diff_block(t: &Tokens, diff: &str) -> El {
    let mut lines = col()
        .key("chip-sheet/diff")
        .role("group")
        .label("Changes")
        .w_full()
        .gap(1.0)
        .padding(10.0)
        .border(1.0, t.edge)
        .fill(t.well);
    if diff.is_empty() {
        return lines.child(text("Nothing differs.").font(ty::MONO).color(t.muted));
    }
    for (i, line) in diff.lines().enumerate() {
        let (ink, fill) = match line.chars().next() {
            Some('+') if !line.starts_with("+++") => (t.text, Some(t.raised)),
            Some('-') if !line.starts_with("---") => (t.muted, None),
            Some('@') => (t.faint, None),
            _ if line.starts_with("---") || line.starts_with("+++") => (t.faint, None),
            _ => (t.muted, None),
        };
        let shown = if line.is_empty() { " " } else { line };
        let mut r = row()
            .key(format!("chip-sheet/diff/{i}"))
            .w_full()
            .px(4.0)
            .child(
                text(shown.to_owned())
                    .font(ty::MONO)
                    .color(ink)
                    .wrap()
                    .w_full(),
            );
        if let Some(f) = fill {
            r = r.fill(f);
        }
        lines = lines.child(r);
    }
    lines
}

fn footer<'a>(t: &Tokens, s: &State, c: &Confirm, modal: console::Modal<'a>) -> console::Modal<'a> {
    let cancel = |label: &str| {
        console::button(t, "chip-sheet/cancel", label)
            .autofocus()
            .press_on_return()
            .on_press(|s: &mut State| s.close_sheet())
    };
    if c.refused {
        return modal.person_only(cancel("Close"), None, Tier::Secondary);
    }
    let (label, key) = match &c.sheet {
        Sheet::Save(_) => ("Write chip", "chip-sheet/confirm"),
        Sheet::Undo(p) => (p.confirm, "chip-sheet/confirm"),
        Sheet::SkillSet(p) => (
            match p.value {
                cyber_core::skills::SkillValue::Off => "Turn skill off",
                cyber_core::skills::SkillValue::On => "Turn skill on",
            },
            "chip-sheet/confirm",
        ),
        Sheet::SkillUndo(_) => ("Put back skill", "chip-sheet/confirm"),
    };
    let can = s.person.why_not().is_none();
    let mut confirm = crate::ui::button::screen_primary(t, key, label)
        .enabled(can)
        .build();
    if can {
        confirm = match &c.sheet {
            Sheet::Save(_) => confirm.on_press(|s: &mut State| s.confirm_save()),
            Sheet::Undo(_) => confirm.on_press(|s: &mut State| s.confirm_undo()),
            Sheet::SkillSet(_) => confirm.on_press(|s: &mut State| s.confirm_skill_set()),
            Sheet::SkillUndo(_) => confirm.on_press(|s: &mut State| s.confirm_skill_undo()),
        };
    }
    modal.person_only(cancel("Cancel"), Some(confirm), Tier::Secondary)
}
