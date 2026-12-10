//! The Loadout's confirmation sheets and its toasts (`docs/designs/desktop.md`, "Saving and
//! undoing a chip", Components: Confirmation sheet, Toast with undo).
//!
//! A sheet comes before every write: it shows the change in full, and its confirm button is
//! never the default one: the sheet focuses **Not now**, so Return and Space press that, never
//! the button that writes. Only the confirm button's handler (`State::confirm_save`,
//! `State::confirm_undo`) builds the proof of the person.

use rune::{Curve, Easing, Edge, El, LiveRegion, Shadow, Transition, col, el, row, text};
use rune_kit::{Dialog, Kit};

use crate::State;
use crate::loadout_edit::{Confirm, Sheet, Toast};
use crate::skill_edit;
use crate::tokens::{Tokens, motion};
use crate::ui::{glass, ty};

/// A diff of at most this many lines sizes the sheet to fit; a longer one scrolls in a fixed
/// height.
const FIT_LINES: usize = 16;

/// Adds the confirmation sheet and the toasts to `layer`.
pub fn build(t: &Tokens, kit: &Kit, s: &State, layer: &mut Vec<El>) {
    if let Some(c) = &s.confirm {
        sheet(t, kit, s, c, layer);
    }
    if !s.toasts.is_empty() {
        layer.push(toasts(t, s));
    }
}

fn sheet(t: &Tokens, kit: &Kit, s: &State, c: &Confirm, layer: &mut Vec<El>) {
    let (key, title, diff) = match &c.sheet {
        Sheet::Save(p) => (
            "chip-save",
            if p.new_chip {
                format!("New chip {}", p.name)
            } else {
                format!("Save chip {}", p.name)
            },
            &p.diff,
        ),
        Sheet::Undo(p) => (
            "chip-undo",
            if p.deletes {
                format!("Undo: delete chip {}", p.name)
            } else {
                format!("Undo last save of {}", p.name)
            },
            &p.diff,
        ),
        Sheet::SkillSet(p) => ("skill-set", skill_edit::set_title(p), &p.shown),
        Sheet::SkillUndo(p) => ("skill-undo", skill_edit::undo_title(p), &p.shown),
    };
    let long = diff.lines().count() > FIT_LINES;
    let dialog = Dialog::new(key, title)
        .open(true)
        .width(660.0)
        .body_padded(true)
        .body_scrollable(true)
        .footer(footer(t, s, c))
        .on_close(|s: &mut State| s.close_sheet())
        .child(body(t, c));
    let dialog = if long {
        dialog.height(600.0)
    } else {
        dialog.fit()
    };
    dialog.build(kit, layer);
}

/// What the sheet says: the summary or the question, anything else to read, the diff.
fn body(t: &Tokens, c: &Confirm) -> El {
    let skill_lead;
    let (lead, notes, diff): (&str, &[String], &str) = match &c.sheet {
        Sheet::Save(p) => (&p.summary, &p.notes, &p.diff),
        Sheet::Undo(p) => (&p.question, &[], &p.diff),
        // A switch's sheet says the one key and the file it lands in, never the rest of the file.
        Sheet::SkillSet(p) => {
            skill_lead = skill_edit::set_lead(p, &p.file.display().to_string());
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
    out = out.child(match &c.sheet {
        Sheet::SkillSet(_) | Sheet::SkillUndo(_) => key_block(t, diff),
        _ => diff_block(t, diff),
    });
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

/// The lines above a switch's question: the file, the one key's change, whether the file is
/// reformatted, and what is documented about sessions. Geist Mono, as the CLI prints them.
fn key_block(t: &Tokens, lines: &str) -> El {
    let mut out = col()
        .key("chip-sheet/diff")
        .role("group")
        .label("The change")
        .w_full()
        .gap(3.0)
        .padding(10.0)
        .radius(12.0)
        .border(1.0, t.edge)
        .fill(t.glass[1]);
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

/// The unified diff, in Geist Mono, with hidden characters already escaped. Added lines sit on
/// raised glass and removed lines are muted: the `+` and `-` say it, never a colour.
fn diff_block(t: &Tokens, diff: &str) -> El {
    let mut lines = col()
        .key("chip-sheet/diff")
        .role("group")
        .label("Changes")
        .w_full()
        .gap(1.0)
        .padding(10.0)
        .radius(12.0)
        .border(1.0, t.edge)
        .fill(t.glass[1]);
    if diff.is_empty() {
        // A deletion of nothing, or a text equal to the file: there is nothing to show.
        return lines.child(text("Nothing differs.").font(ty::MONO).color(t.muted));
    }
    for (i, line) in diff.lines().enumerate() {
        let (ink, fill) = match line.chars().next() {
            Some('+') if !line.starts_with("+++") => (t.text, Some(t.glass_raised[1])),
            Some('-') if !line.starts_with("---") => (t.muted, None),
            Some('@') => (t.faint, None),
            _ if line.starts_with("---") || line.starts_with("+++") => (t.faint, None),
            _ => (t.muted, None),
        };
        // An empty line still takes its height.
        let shown = if line.is_empty() { " " } else { line };
        let mut r = row()
            .key(format!("chip-sheet/diff/{i}"))
            .w_full()
            .px(4.0)
            .radius(4.0)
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

/// **Not now** first, focused; the confirm button second, never the default. A sheet that can't
/// go on only closes.
fn footer(t: &Tokens, s: &State, c: &Confirm) -> El {
    let close = |label: &str| {
        glass::capsule_button(t, "chip-sheet/cancel", label, false)
            .autofocus()
            .press_on_return()
            .on_press(|s: &mut State| s.close_sheet())
    };
    if c.refused {
        return row().gap(10.0).child(close("Close"));
    }
    let (label, key) = match &c.sheet {
        Sheet::Save(_) => ("Write chip", "chip-sheet/confirm"),
        Sheet::Undo(p) => (p.confirm, "chip-sheet/confirm"),
        Sheet::SkillSet(p) => (
            match p.value {
                hippo_core::skills::SkillValue::Off => "Turn skill off",
                hippo_core::skills::SkillValue::On => "Turn skill on",
            },
            "chip-sheet/confirm",
        ),
        Sheet::SkillUndo(_) => ("Put back skill", "chip-sheet/confirm"),
    };
    // The one primary action of the sheet is lime, but never the one Return presses.
    let mut confirm = glass::capsule_button(t, key, label, true);
    if s.person.why_not().is_some() {
        confirm = confirm.disabled(true);
    } else {
        confirm = match &c.sheet {
            Sheet::Save(_) => confirm.on_press(|s: &mut State| s.confirm_save()),
            Sheet::Undo(_) => confirm.on_press(|s: &mut State| s.confirm_undo()),
            Sheet::SkillSet(_) => confirm.on_press(|s: &mut State| s.confirm_skill_set()),
            Sheet::SkillUndo(_) => confirm.on_press(|s: &mut State| s.confirm_skill_undo()),
        };
    }
    row().gap(10.0).child(close("Not now")).child(confirm)
}

// ------------------------------------------------------------------- toasts

/// The toasts, bottom right, newest last, in a status region that announces each one.
fn toasts(t: &Tokens, s: &State) -> El {
    let mut stack = col()
        .key("toasts")
        .role("region")
        .label("Notifications")
        .gap(10.0)
        .pin(None, None, Some(24.0), Some(24.0));
    for toast in &s.toasts {
        stack = stack.child(toast_view(t, toast));
    }
    stack
}

fn toast_view(t: &Tokens, toast: &Toast) -> El {
    let id = toast.id;
    let (y, blur, color) = t.shadow;
    let mut top = col().gap(2.0).grow(1.0).min_w(0.0).child(
        text(toast.title.clone())
            .font(ty::LEAD)
            .color(t.text)
            .wrap()
            .w_full(),
    );
    if let Some(d) = &toast.detail {
        top = top.child(
            text(d.clone())
                .font(ty::BODY)
                .color(t.muted)
                .wrap()
                .w_full(),
        );
    }
    let mut actions = row().gap(8.0).center_y();
    if let Some(name) = toast.undo.clone() {
        actions = actions.child(
            glass::capsule_button(t, &format!("toast/{id}/undo"), "Undo", false)
                .on_press(move |s: &mut State| s.open_undo_sheet(&name)),
        );
    }
    if let Some(profile) = toast.undo_skill.clone() {
        actions = actions.child(
            glass::capsule_button(t, &format!("toast/{id}/undo"), "Undo", false)
                .on_press(move |s: &mut State| s.open_skill_undo_sheet(&profile)),
        );
    }
    actions = actions.child(
        glass::capsule_button(t, &format!("toast/{id}/close"), "Dismiss", false)
            .on_press(move |s: &mut State| s.dismiss_toast(id)),
    );
    let sentence = match &toast.detail {
        Some(d) => format!("{}. {d}", toast.title),
        None => toast.title.clone(),
    };
    // The glass is translucent, so it sits on an opaque base: a toast over the editor must not
    // show the buttons through it. It comes in from the bottom edge and leaves the same way, on
    // the app's sheet timings; Reduce Motion and a change nobody caused play none of it.
    col()
        .key(format!("toast/{id}"))
        .role("status")
        .label(sentence)
        .live_region(LiveRegion::Polite)
        .w(360.0)
        .radius(16.0)
        .continuous_corners()
        .fill(t.canvas)
        .shadow(y, blur, color)
        .transition(Transition::move_edge(Edge::Bottom))
        .transition_motion(
            Curve::tween(motion::SHEET_IN, Easing::EASE_OUT),
            Curve::tween(motion::SHEET_OUT, Easing::EASE_OUT),
        )
        .child(
            col()
                .w_full()
                .padding(14.0)
                .gap(10.0)
                .radius(16.0)
                .continuous_corners()
                .gradient(t.glass_raised[0], t.glass_raised[1])
                .border(1.0, t.edge_strong)
                .box_shadow(Shadow {
                    y: 1.0,
                    blur: 0.0,
                    color: t.highlight,
                    inset: true,
                    ..Shadow::default()
                })
                .child(top)
                .child(row().w_full().child(el().grow(1.0)).child(actions)),
        )
}
