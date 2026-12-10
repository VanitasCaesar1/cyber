//! Settings › Instincts, chips and skills (`docs/designs/desktop.md`, "Instincts, chips and
//! skills"): the base each agent starts with, the holdout, the chips and their defaults, and the
//! skills each agent has installed, with a switch on Claude Code's personal ones.
//!
//! The page shows what is on disk. A change either copies a real CLI command (the holdout, the
//! default chips, a plugin's switch) or goes through the person-only write path behind the
//! confirmation sheet (a skill's switch, `skill_edit.rs`). Nothing on it writes silently.

use rune::{El, Tx, col, el, row, text};

use crate::State;
use crate::data::Fix;
use crate::home::copier;
use crate::instincts::{
    ADD_DEFAULT_COMMAND, BaseRow, Control, DefaultRow, HOLDOUT_WARNING, HoldoutRow, LAUNCHER_LINE,
    SkillRow, holdout_command,
};
use crate::loadout::{CAP_BYTES, ChipRow, Health, State as ChipState, grouped, health};
use crate::settings::SettingsData;
use crate::settings_view::{copied, empty};
use crate::shell::Section;
use crate::tokens::Tokens;
use crate::ui::{chip_mark, console, skill_switch, ty};

/// The design of chips and defaults, which the page links to.
pub const CHIPS_DOC_URL: &str =
    "https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/chips.md";
pub const DEFAULTS_DOC_URL: &str =
    "https://github.com/VanitasCaesar1/hippo/blob/main/docs/designs/chips.md#the-default-chip";

/// What to copy so Claude Code's own menu does what the switch can't.
pub const SKILLS_MENU: &str = "/skills";

/// The page's content.
pub fn pane(t: &Tokens, s: &State, d: &SettingsData) -> El {
    let Some(home) = s.data.as_ref() else {
        return col();
    };
    col()
        .key("instincts")
        .w_full()
        .gap(26.0)
        .child(instincts(t, s, d, &home.loadout))
        .child(chips(t, s, d, &home.loadout))
        .child(skills(t, s, d))
}

// ------------------------------------------------------------------- pieces

/// A part's heading: the name in small capitals, its count when it has one, and a line after.
fn part_head(t: &Tokens, name: &str, count: Option<usize>, after: Option<String>) -> El {
    let mut r = row()
        .gap(10.0)
        .center_y()
        .role("heading")
        .level(3)
        .label(match count {
            Some(n) => format!("{name}, {n}"),
            None => name.to_owned(),
        })
        .child(text(name.to_uppercase()).font(ty::TITLE).color(t.muted));
    if let Some(n) = count {
        r = r.child(text(n.to_string()).font(ty::NUMBER).color(t.faint));
    }
    if let Some(a) = after {
        r = r.child(text(a).font(ty::BODY).color(t.faint).truncate());
    }
    r
}

/// A copy button that says what it copies: "Copy off command", then "Copied". The command is
/// in the hover text, and it is the CLI's own.
fn copy_command(t: &Tokens, s: &State, key: &str, idle: &str, command: &str) -> El {
    let label = if copied(s, key) { "Copied" } else { idle };
    console::button(t, key, label, false)
        .label(format!("{label}: {command}"))
        .help(command.to_owned())
        .on_press(copier(key, command.to_owned()))
}

/// A link that opens in the person's browser: the app opens no connection of its own.
fn link_button(t: &Tokens, key: &str, label: &str, url: &'static str) -> El {
    console::button(t, key, label, false).on_press(move |s: &mut State, tx: &mut Tx| {
        s.problem = tx
            .open_url(url)
            .err()
            .map(|e| format!("Can't open the link: {e}"));
    })
}

fn dot(color: rune::Color) -> El {
    el().size(7.0, 7.0).radius(3.5).fill(color)
}

fn problem_line(t: &Tokens, key: &str, problem: &str) -> El {
    text(problem.to_owned())
        .key(key.to_owned())
        .role("alert")
        .font(ty::BODY)
        .color(t.bad)
        .wrap()
        .w_full()
}

/// Rows in one raised card, a hairline between each: a list of chips, defaults or skills reads
/// as a table, not as a stack of cards.
fn table(t: &Tokens, key: &str, rows: Vec<El>) -> El {
    let mut card = console::inset(t)
        .key(key.to_owned())
        .role("list")
        .w_full()
        .padding(6.0)
        .gap(0.0);
    let last = rows.len().saturating_sub(1);
    for (i, r) in rows.into_iter().enumerate() {
        card = card.child(r);
        if i != last {
            card = card.child(el().w_full().h(1.0).fill(t.edge));
        }
    }
    card
}

/// One row of a [`table`]: padded, and lit under the pointer.
fn table_row(t: &Tokens, key: String, label: String) -> El {
    row()
        .key(key)
        .role("group")
        .label(label)
        .w_full()
        .px(10.0)
        .py(8.0)
        .center_y()
        .gap(12.0)
        .hover_fill(t.raised.alpha(0.35))
}

// ---------------------------------------------------------------- instincts

fn instincts(t: &Tokens, s: &State, d: &SettingsData, loadout: &crate::loadout::LoadoutData) -> El {
    let user_home = s.dirs.user_home.as_deref();
    let folder = hippo_core::hooks::shorten(&loadout.folder, user_home);
    let mut out = col()
        .key("instincts/part")
        .w_full()
        .gap(10.0)
        .child(part_head(
            t,
            "Instincts",
            None,
            Some(if loadout.on {
                format!("Chips on \u{b7} {folder}")
            } else {
                "Chips off".to_owned()
            }),
        ));
    if !loadout.on {
        out = out.child(chips_off(t, s, &folder, loadout.create.as_ref()));
    }
    if d.instincts.bases.is_empty() {
        out = out.child(
            text("No agent with a base file found.")
                .key("instincts/base/none")
                .font(ty::BODY)
                .color(t.muted),
        );
    }
    for (i, b) in d.instincts.bases.iter().enumerate() {
        out = out.child(base_line(t, i, b));
    }
    if let Some(p) = &s.problem {
        out = out.child(problem_line(t, "instincts/problem", p));
    }
    out.child(holdout_line(t, s, &d.instincts.holdout))
}

/// The chips folder is not there: the sentence, the path with Copy, and the link. hippo never
/// creates the folder (chips.md), so the command is the person's to run.
fn chips_off(t: &Tokens, s: &State, folder: &str, create: Option<&Fix>) -> El {
    let mut actions = row().gap(8.0).center_y();
    if let Some(fix) = create {
        actions = actions.child(
            console::button(
                t,
                "instincts/chips-off/copy",
                if copied(s, "instincts/chips-off/copy") {
                    "Copied"
                } else {
                    "Copy command"
                },
                true,
            )
            .label(format!("Copy command: {}", fix.label))
            .help(fix.command.clone())
            .on_press(copier("instincts/chips-off/copy", fix.command.clone())),
        );
    }
    actions = actions.child(link_button(
        t,
        "instincts/chips-off/read",
        "Read how chips work",
        CHIPS_DOC_URL,
    ));
    console::inset(t)
        .key("instincts/chips-off")
        .role("group")
        .label(format!("Chips are off. Create {folder} to turn chips on."))
        .w_full()
        .gap(8.0)
        .child(
            text("Create this folder to turn chips on")
                .font(ty::LEAD)
                .color(t.text),
        )
        .child(text(folder.to_owned()).font(ty::MONO).color(t.muted))
        .child(actions)
}

fn base_line(t: &Tokens, index: usize, b: &BaseRow) -> El {
    let size = match b.size {
        Some(n) => format!("{} B", grouped(n)),
        None => "none".to_owned(),
    };
    let key = format!("instincts/base/{index}");
    let mut line = row()
        .key(key.clone())
        .role("group")
        .label(format!("Base, {}: {}, {size}", b.name, b.shown))
        .w_full()
        .center_y()
        .gap(12.0)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    row()
                        .gap(8.0)
                        .center_y()
                        .child(text("BASE").font(ty::TITLE).color(t.faint))
                        .child(text(b.name.clone()).font(ty::LEAD).color(t.text).truncate()),
                )
                .child(
                    text(b.shown.clone())
                        .font(ty::MONO)
                        .color(t.muted)
                        .truncate()
                        .help(b.path.display().to_string()),
                ),
        )
        .child(text(size).font(ty::NUMBER).color(t.muted));
    if let Some(target) = b.open.clone() {
        line = line.child(
            console::button(t, &format!("{key}/open"), "Open", false)
                .label(format!("Open {} for {}", file_name(&target), b.name))
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    // Looked at again now: the file may have been swapped for another since the read.
                    s.problem = match crate::instincts::openable(&target) {
                        Some(path) => tx
                            .open_path(&path)
                            .err()
                            .map(|e| format!("Can't open the base: {e}")),
                        None => Some("Not opened: the base is not a Markdown file.".to_owned()),
                    };
                }),
        );
    }
    line
}

fn file_name(p: &std::path::Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The holdout, as `config.toml` has it, with the command that turns it the other way. The
/// counts come with `hippo stats scorecard` (scorecard.md's PR 4), which has not merged.
fn holdout_line(t: &Tokens, s: &State, h: &HoldoutRow) -> El {
    let word = if h.on { "Holdout on" } else { "Holdout off" };
    let under = if h.on {
        "1 default pick in 2 goes without its chip, so the Scorecard can compare."
    } else {
        "Every session with a default chip gets it."
    };
    let hover = match (&h.since, h.on) {
        (Some(day), true) => format!("The first arm was logged on {day}."),
        (None, true) => "No arm has been logged yet.".to_owned(),
        _ => "The Scorecard's holdout is off.".to_owned(),
    };
    let command = holdout_command(h.on);
    let idle = if h.on {
        "Copy off command"
    } else {
        "Copy on command"
    };
    row()
        .key("instincts/holdout")
        .role("group")
        .label(format!("{word}: {under}"))
        .w_full()
        .center_y()
        .gap(12.0)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    row()
                        .key("instincts/holdout/state")
                        .gap(8.0)
                        .center_y()
                        .help(hover)
                        .child(dot(if h.on { t.bright } else { t.faint }))
                        .child(text(word).font(ty::LEAD).color(t.text)),
                )
                .child(text(under).font(ty::BODY).color(t.muted).wrap().w_full()),
        )
        .child(copy_command(t, s, "instincts/holdout/copy", idle, &command))
}

// -------------------------------------------------------------------- chips

fn chips(t: &Tokens, s: &State, d: &SettingsData, loadout: &crate::loadout::LoadoutData) -> El {
    if !loadout.on {
        return col().key("instincts/chips/off");
    }
    let mut out = col()
        .key("instincts/chips")
        .w_full()
        .gap(10.0)
        .child(part_head(t, "Chips", Some(loadout.chips.len()), None));
    if loadout.chips.is_empty() {
        out = out.child(
            empty(
                t,
                s,
                "instincts/chips/empty",
                "Write your first chip",
                "A chip holds the instructions for one kind of work; each session gets one.",
                None,
            )
            .child(
                console::button(t, "instincts/chips/empty/open", "Open in Loadout", true)
                    .on_press(|s: &mut State| s.section = Section::Loadout),
            ),
        );
    }
    if !loadout.chips.is_empty() {
        out = out.child(table(
            t,
            "instincts/chips/list",
            loadout.chips.iter().map(|c| chip_line(t, c)).collect(),
        ));
    }
    out.child(defaults(t, s, d))
}

fn chip_line(t: &Tokens, c: &ChipRow) -> El {
    let fraction = format!("{} / {} B", grouped(c.bytes), grouped(CAP_BYTES));
    let dot_color = match (&c.state, health(c.bytes, CAP_BYTES)) {
        (ChipState::Fits, Health::Near) => t.warn,
        (ChipState::Fits, _) => t.ok,
        _ => t.bad,
    };
    let name = c.name.clone();
    let words = c.state.words();
    table_row(
        t,
        format!("instincts/chip/{}", c.name),
        format!("{}: {fraction}, {words}", c.name),
    )
    .child(chip_mark::mark(t, &c.name, c.letter))
    .child(
        text(c.name.clone())
            .font(ty::LEAD)
            .color(t.text)
            .truncate()
            .w(120.0),
    )
    .child(
        // The size against the cap as a tick meter with its number beside it; the row's
        // accessible name has the full "118 / 9 000 B".
        console::meter_row(
            t,
            &format!("instincts/chip/{}/size", c.name),
            &format!("Size, {fraction}"),
            &format!("{} B", grouped(c.bytes)),
            console::Ticks::of(c.bytes as f64, CAP_BYTES as f64),
        )
        .w(210.0),
    )
    .child(
        row()
            .grow(1.0)
            .min_w(0.0)
            .gap(6.0)
            .center_y()
            .child(dot(dot_color))
            .child(text(words.to_uppercase()).font(ty::TITLE).color(t.muted)),
    )
    .child(
        console::button(
            t,
            &format!("instincts/chip/{}/open", c.name),
            "Open in Loadout",
            false,
        )
        .label(format!("Open {} in Loadout", c.name))
        .on_press(move |s: &mut State| {
            s.section = Section::Loadout;
            s.select_chip(&name);
        }),
    )
}

/// The `chip_defaults` entries, the commands that change them, and the launcher's variable.
fn defaults(t: &Tokens, s: &State, d: &SettingsData) -> El {
    let i = &d.instincts;
    let mut out = col()
        .key("instincts/defaults")
        .w_full()
        .gap(8.0)
        .child(part_head(t, "Default chips", Some(i.defaults.len()), None));
    if i.defaults.is_empty() {
        out = out.child(
            text("No default chip is set.")
                .key("instincts/defaults/none")
                .font(ty::BODY)
                .color(t.muted),
        );
    }
    if !i.defaults.is_empty() {
        out = out.child(table(
            t,
            "instincts/defaults/list",
            i.defaults
                .iter()
                .enumerate()
                .map(|(n, r)| default_line(t, s, n, r))
                .collect(),
        ));
    }
    out = out
        .child(
            row()
                .key("instincts/defaults/add")
                .role("group")
                .label(format!("Set a default: {ADD_DEFAULT_COMMAND}"))
                .w_full()
                .center_y()
                .gap(12.0)
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(text("Set a default").font(ty::LEAD).color(t.text))
                        .child(
                            text(ADD_DEFAULT_COMMAND)
                                .font(ty::MONO)
                                .color(t.muted)
                                .wrap()
                                .w_full(),
                        ),
                )
                .child(copy_command(
                    t,
                    s,
                    "instincts/defaults/add/copy",
                    "Copy command",
                    ADD_DEFAULT_COMMAND,
                )),
        )
        .child(
            row()
                .w_full()
                .center_y()
                .gap(12.0)
                .child(
                    text(LAUNCHER_LINE)
                        .key("instincts/defaults/launcher")
                        .font(ty::BODY)
                        .color(t.muted)
                        .wrap()
                        .grow(1.0)
                        .min_w(0.0),
                )
                .child(link_button(
                    t,
                    "instincts/defaults/read",
                    "Read about defaults",
                    DEFAULTS_DOC_URL,
                )),
        );
    if i.holdout.on {
        out = out.child(
            row()
                .key("instincts/defaults/holdout")
                .role("group")
                .label(HOLDOUT_WARNING)
                .gap(8.0)
                .center_y()
                .child(dot(t.warn))
                .child(
                    text(HOLDOUT_WARNING)
                        .font(ty::BODY)
                        .color(t.text)
                        .wrap()
                        .grow(1.0)
                        .min_w(0.0),
                ),
        );
    }
    out
}

fn default_line(t: &Tokens, s: &State, index: usize, r: &DefaultRow) -> El {
    let key = format!("instincts/default/{index}");
    let mut who = row().gap(8.0).center_y();
    if let (Some(chip), Some(letter)) = (&r.chip, r.letter) {
        who = who
            .child(chip_mark::mark(t, chip, letter))
            .child(text(chip.clone()).font(ty::LEAD).color(t.text));
    }
    let mut left = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(
            text(r.scope.clone())
                .font(ty::BODY)
                .color(t.muted)
                .truncate(),
        )
        .child(who);
    if let Some(p) = &r.problem {
        left = left.child(
            row().gap(6.0).center_y().child(dot(t.warn)).child(
                text(p.clone())
                    .font(ty::BODY)
                    .color(t.text)
                    .wrap()
                    .grow(1.0)
                    .min_w(0.0),
            ),
        );
    }
    let sentence = match (&r.chip, &r.problem) {
        (Some(c), None) => format!("{}: {c}", r.scope),
        (Some(c), Some(p)) => format!("{}: {c}. {p}", r.scope),
        (None, Some(p)) => format!("{}: {p}", r.scope),
        (None, None) => r.scope.clone(),
    };
    table_row(t, key.clone(), format!("Default, {sentence}"))
        .child(left)
        .child(copy_command(
            t,
            s,
            &format!("{key}/copy"),
            "Copy remove command",
            &r.remove.command,
        ))
}

// ------------------------------------------------------------------- skills

fn skills(t: &Tokens, s: &State, d: &SettingsData) -> El {
    let i = &d.instincts;
    let mut out = col()
        .key("instincts/skills")
        .w_full()
        .gap(10.0)
        .child(part_head(t, "Skills", Some(i.skills.len()), None))
        .child(check_line(t, s));
    for (n, why) in i.unusable.iter().enumerate() {
        out = out.child(problem_line(
            t,
            &format!("instincts/skills/unusable/{n}"),
            &format!("{why}. Its skills are read-only."),
        ));
    }
    if let Some(p) = &s.skill_problem {
        out = out.child(problem_line(t, "instincts/skills/problem", p));
    }
    if i.skills.is_empty() {
        return out.child(empty(
            t,
            s,
            "instincts/skills/empty",
            "No skills yet",
            "A skill is a folder with a SKILL.md that an agent loads when it needs it.",
            Some(Fix {
                label: "Create the skills folder".to_owned(),
                command: "mkdir -p ~/.claude/skills".to_owned(),
            }),
        ));
    }
    let offered = s.switch_offered();
    out = out.child(table(
        t,
        "instincts/skills/list",
        i.skills
            .iter()
            .map(|r| skill_line(t, s, d, r, offered))
            .collect(),
    ));
    out.child(
        text("Only Claude Code's personal skills have a switch. Codex's and a plugin's are read-only here.")
            .key("instincts/skills/note")
            .font(ty::BODY)
            .color(t.faint)
            .wrap()
            .w_full(),
    )
}

/// The version check's answer: the binary and its version, or why the skills are read-only and
/// what to do instead.
fn check_line(t: &Tokens, s: &State) -> El {
    let user_home = s.dirs.user_home.as_deref();
    let Some(found) = &s.claude else {
        return text("Checking Claude Code\u{2026}")
            .key("instincts/skills/check")
            .font(ty::BODY)
            .color(t.muted);
    };
    match found.check.why_read_only(user_home) {
        None => text(found.check.found(user_home).unwrap_or_default())
            .key("instincts/skills/check")
            .role("status")
            .font(ty::MONO)
            .color(t.muted),
        Some(why) => {
            let why = crate::words::plain(&why);
            row()
                .key("instincts/skills/check")
                .role("group")
                .label(format!("{why}. Use /skills in Claude Code."))
                .w_full()
                .center_y()
                .gap(12.0)
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(
                            row().gap(8.0).center_y().child(dot(t.warn)).child(
                                text(why)
                                    .font(ty::BODY)
                                    .color(t.text)
                                    .wrap()
                                    .grow(1.0)
                                    .min_w(0.0),
                            ),
                        )
                        .child(
                            text("Skills are read-only. Use /skills in Claude Code.")
                                .font(ty::BODY)
                                .color(t.muted),
                        ),
                )
                .child(copy_command(
                    t,
                    s,
                    "instincts/skills/check/copy",
                    "Copy /skills",
                    SKILLS_MENU,
                ))
        }
    }
}

fn skill_line(t: &Tokens, s: &State, d: &SettingsData, r: &SkillRow, offered: bool) -> El {
    let key = format!("instincts/skill/{}", r.key);
    let mut source = format!("{} \u{b7} {}", r.from, r.seen_by);
    if let Some(to) = &r.comes_from {
        source = format!("{source} \u{b7} linked to {to}");
    }
    let mut first = row()
        .gap(10.0)
        .center_y()
        .child(text(r.name.clone()).font(ty::LEAD).color(t.text).truncate());
    if let Some(desc) = &r.description {
        first = first.child(
            text(desc.clone())
                .font(ty::BODY)
                .color(t.muted)
                .truncate()
                .grow(1.0)
                .min_w(0.0)
                .help_when_truncated(desc.clone()),
        );
    }
    let mut right = row().gap(10.0).center_y();
    let state_words: String;
    // What the row says under its source: why it has no switch, when it has none.
    let mut why_line: Option<String> = None;
    let mut mono_line: Option<String> = None;
    match &r.control {
        Control::Switch { on } => {
            state_words = if *on { "On" } else { "Off" }.to_owned();
            let person = s.person.why_not_to("Changing a skill");
            if offered {
                let profile = r.profile.clone().unwrap_or_default();
                if person.is_none() && d.instincts.undo_for(&profile, &r.name, *on) {
                    let undo_profile = profile.clone();
                    right = right.child(
                        console::button(t, &format!("{key}/undo"), "Undo", false)
                            .label(format!("Undo the last switch of {}", r.name))
                            .on_press(move |s: &mut State| s.open_skill_undo_sheet(&undo_profile)),
                    );
                }
                let (name, on) = (r.name.clone(), *on);
                let mut sw = skill_switch::skill_switch(
                    t,
                    &format!("{key}/switch"),
                    &format!("{} for {}", r.name, r.seen_by),
                    on,
                    person.is_none(),
                );
                if let Some(why) = person {
                    sw = sw.help(why);
                } else {
                    sw = sw.on_press(move |s: &mut State| s.open_skill_sheet(&profile, &name, on));
                }
                right = right.child(sw);
            } else {
                // No confirmed Claude Code: the state in words, no switch.
                right = right.child(
                    console::pill(t, &state_words, Some(if *on { t.ok } else { t.faint }))
                        .help("Read-only until Claude Code 2.1.129 or later is found".to_owned()),
                );
            }
        }
        Control::Words { words, why } => {
            state_words = words.clone();
            why_line = Some(why.clone());
            right = right.child(console::pill(t, words, None).help(why.clone()));
        }
        Control::Plugin { command } => {
            state_words = "Plugin".to_owned();
            mono_line = Some(command.clone());
            right = right.child(copy_command(
                t,
                s,
                &format!("{key}/copy"),
                "Copy command",
                command,
            ));
        }
        Control::ReadOnly { why } => {
            state_words = "Read only".to_owned();
            why_line = Some(why.clone());
            right = right.child(console::pill(t, "Read only", None).help(why.clone()));
        }
    }
    let mut left = col().grow(1.0).min_w(0.0).gap(2.0).child(first).child(
        text(match &why_line {
            Some(why) => format!("{source} \u{b7} {why}"),
            None => source.clone(),
        })
        .font(ty::BODY)
        .color(t.faint)
        .truncate(),
    );
    if let Some(command) = mono_line {
        left = left.child(
            text(command.clone())
                .font(ty::MONO)
                .color(t.muted)
                .truncate()
                .help_when_truncated(command),
        );
    }
    table_row(t, key, format!("{}: {state_words}. {source}", r.name))
        .child(left)
        .child(right)
}
