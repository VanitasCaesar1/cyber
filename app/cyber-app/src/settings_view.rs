use rune::{El, ScrollSpec, Tx, col, el, row, text, text_input};

use crate::State;
use crate::settings::{AgentSummary, SettingsData, summarize};
use crate::settings_edit::{Field, SAVED_NOT_MOVED};
use crate::tokens::{Tokens, space};
use crate::ui::button::{Button, Size, Tier, spinner, switch};
use crate::ui::error::{Action, ActionKind, action_button, field_error};
use crate::ui::icons::{self, Icon};
use crate::ui::rows::{
    Cell, SettingsRow, TableRow, button_width, bytes_text, group, path_text, segmented,
    segmented_width, table, value_width,
};
use crate::ui::state::{self, BlockSize, EmptyKind, Preview};
use crate::ui::{console, ty};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pane {
    #[default]
    General,
    Agents,
    Learning,
    Schedule,
    Instincts,
    Advanced,
}

impl Pane {
    pub const ALL: [Pane; 6] = [
        Pane::General,
        Pane::Agents,
        Pane::Learning,
        Pane::Schedule,
        Pane::Instincts,
        Pane::Advanced,
    ];

    pub fn icon(self) -> Icon {
        match self {
            Pane::General => Icon::General,
            Pane::Agents => Icon::Agents,
            Pane::Learning => Icon::Learning,
            Pane::Schedule => Icon::Schedule,
            Pane::Instincts => Icon::Chips,
            Pane::Advanced => Icon::Advanced,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Pane::General => "General",
            Pane::Agents => "Agents",
            Pane::Learning => "Learning",
            Pane::Schedule => "Schedule",
            Pane::Instincts => "Session start and skills",
            Pane::Advanced => "Advanced",
        }
    }

    fn slug(self) -> &'static str {
        match self {
            Pane::General => "general",
            Pane::Agents => "agents",
            Pane::Learning => "learning",
            Pane::Schedule => "schedule",
            Pane::Instincts => "instincts",
            Pane::Advanced => "advanced",
        }
    }

    pub fn step(self, delta: isize) -> Pane {
        let i = Pane::ALL.iter().position(|p| *p == self).unwrap_or(0) as isize;
        Pane::ALL[(i + delta).clamp(0, Pane::ALL.len() as isize - 1) as usize]
    }
}

static COMPACT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub const COMPACT_BELOW: f32 = 900.0;

pub fn set_compact(on: bool) {
    COMPACT.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn compact() -> bool {
    COMPACT.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn widths<'a>(wide: &'a [f32], narrow: &'a [f32]) -> &'a [f32] {
    if compact() { narrow } else { wide }
}

pub fn model_w() -> f32 {
    if compact() {
        space::MODEL_FIELD_COMPACT
    } else {
        space::MODEL_FIELD
    }
}

pub fn screen(t: &Tokens, s: &State) -> El {
    let content = if s.pane == Pane::General {
        general(t, s)
    } else {
        indexed(t, s)
    };
    row()
        .key("settings")
        .w_full()
        .h_full()
        .gap(space::L)
        .child(list(t, s.pane))
        .child(
            col()
                .key(format!("tile/settings/{}", s.pane.slug()))
                .grow(1.0)
                .min_w(0.0)
                .min_h(0.0)
                .gap(space::L)
                .role("group")
                .label(s.pane.label())
                .child(
                    text(s.pane.label())
                        .key("settings/title")
                        .font(ty::ITEM)
                        .color(t.text)
                        .px(space::L)
                        .role("heading")
                        .level(2),
                )
                .child(
                    col()
                        .key("settings/content")
                        .w_full()
                        .grow(1.0)
                        .min_h(0.0)
                        .px(space::L)
                        .gap(space::COZY)
                        .scroll(ScrollSpec::default())
                        .scroll_edge_fade(space::SCROLL_FADE)
                        .child(
                            el().key(format!("settings/pane/{}", s.pane.slug()))
                                .w_full()
                                .max_w(space::SETTINGS_PANE)
                                .child(content),
                        ),
                ),
        )
}

fn indexed(t: &Tokens, s: &State) -> El {
    state::view(
        t,
        "settings/content",
        &s.data,
        std::time::Instant::now(),
        || skeleton(t, s.skeleton),
        |_| el(),
        crate::ui::error::failure_action(t, "settings/failure"),
        |d| {
            state::part(
                t,
                "settings/data",
                &d.settings,
                crate::ui::error::failure_action(t, "settings/data/failure"),
                |data| pane(t, s, data),
            )
        },
    )
}

fn list(t: &Tokens, chosen: Pane) -> El {
    let rows = Pane::ALL.iter().map(|p| {
        let selected = *p == chosen;
        let target = *p;
        let r = row()
            .key(format!("settings/section/{}", p.slug()))
            .role("button")
            .label(p.label())
            .a11y_selected(selected)
            .hit()
            .w_full()
            .h(space::TITLE_ROW)
            .px(space::M)
            .center_y()
            .radius(space::CORNER)
            .continuous_corners()
            .hover_fill(t.raised)
            .press_fill(t.edge)
            .gap(space::S)
            .children(selected.then(|| console::selection_fill(t, "settings/sections")))
            .child(
                icons::icon(
                    p.icon(),
                    if selected { t.text } else { t.muted },
                    space::LIST_ICON,
                )
                .key("icon"),
            )
            .child(
                text(p.label())
                    .key("name")
                    .font(ty::TITLE)
                    .color(if selected { t.text } else { t.muted })
                    .truncate()
                    .a11y_hidden(),
            )
            .help(p.label())
            .on_press(move |s: &mut State| s.pane = target);
        console::quick(console::focusable(r, t))
    });
    col()
        .key("settings/list")
        .role("list")
        .label("Settings sections")
        .focus_group()
        .w(space::SETTINGS_LIST)
        .h_full()
        .gap(space::XS)
        .children(rows)
}

fn skeleton(t: &Tokens, show: bool) -> El {
    let kit = t.kit();
    let bar = |w: f32| console::skeleton_bar(t, &kit, w, space::BAR_H);
    let mut c = col().key("settings/skeleton").w_full().gap(space::S);
    if show {
        let mut boxed = col()
            .w_full()
            .px(space::M)
            .radius(space::CORNER_PANEL)
            .continuous_corners()
            .fill(crate::ui::rows::box_fill(t))
            .border(space::HAIRLINE, t.edge);
        for i in 0..3 {
            boxed = boxed.child(
                row()
                    .w_full()
                    .h(space::ROW_REGULAR)
                    .gap(space::L)
                    .center_y()
                    .border_sides([0.0, 0.0, if i == 2 { 0.0 } else { 1.0 }, 0.0], t.edge)
                    .child(bar(space::SKELETON_LABEL))
                    .child(el().grow(1.0))
                    .child(bar(space::SKELETON_VALUE)),
            );
        }
        c = c.child(bar(space::SKELETON_TITLE)).child(boxed);
    }
    c
}

fn pane(t: &Tokens, s: &State, d: &SettingsData) -> El {
    match s.pane {
        Pane::General => general(t, s),
        Pane::Agents => agents(t, d),
        Pane::Learning => learning(t, s),
        Pane::Schedule => schedule(t, s, d),
        Pane::Instincts => crate::instincts_view::pane(t, s, d),
        Pane::Advanced => advanced(t, s, d),
    }
}

fn page() -> El {
    col().w_full().gap(space::XL)
}

fn general(t: &Tokens, s: &State) -> El {
    let labels = crate::prefs::Appearance::ALL.map(|a| a.label());
    let options: Vec<(&str, bool)> = crate::prefs::Appearance::ALL
        .iter()
        .map(|a| (a.label(), *a == s.appearance))
        .collect();
    let appearance = segmented(
        t,
        "settings/appearance/choice",
        "Appearance",
        &options,
        |s: &mut State, tx: &mut Tx, i: usize| {
            s.set_appearance(crate::prefs::Appearance::ALL[i], tx)
        },
    );
    let appearance = SettingsRow::new("settings/appearance", "Appearance")
        .control(appearance, segmented_width(&labels));
    page()
        .child(group(
            t,
            "settings/general/appearance",
            "Display",
            vec![appearance],
            None,
        ))
        .child(group(
            t,
            "settings/general/startup",
            "Startup",
            vec![login_row(t, s), menu_bar_row(t, s)],
            None,
        ))
        .child(group(
            t,
            "settings/general/welcome",
            "Welcome",
            vec![welcome_row(t, s)],
            None,
        ))
}

fn welcome_row(t: &Tokens, s: &State) -> SettingsRow {
    let again = Button::new(
        t,
        "settings/welcome/again",
        "Run Welcome again",
        Tier::Secondary,
    )
    .enabled(!s.welcome_open() && !s.welcome_asking())
    .build()
    .on_press(|s: &mut State| s.welcome_again());
    SettingsRow::new("settings/welcome", "Setup")
        .secondary("Go through Welcome again, from Hello.")
        .control(again, button_width("Run Welcome again", Size::Regular))
}

fn menu_bar_row(t: &Tokens, s: &State) -> SettingsRow {
    let sw = console::toggle(
        t,
        "settings/menubar/switch",
        "Menu-bar item",
        s.menu_bar,
        true,
    )
    .on_press(|s: &mut State| {
        let on = !s.menu_bar;
        s.set_menu_bar(on);
    });
    SettingsRow::new("settings/menubar", "Menu-bar item")
        .secondary("Closing the window keeps Cyber here. Off, it quits.")
        .control(sw, space::SWITCH_COLUMN)
}

fn login_row(t: &Tokens, s: &State) -> SettingsRow {
    let why = s.person.why_not_to("Changing Open at login");
    let mut sw = switch(
        t,
        "settings/login/switch",
        "Open at login",
        &s.login.sw,
        why.is_none(),
        false,
    );
    if let Some(why) = &why {
        sw = sw.help(why.clone());
    } else if !s.login.sw.running() {
        sw = sw.on_press(|s: &mut State| s.press_login());
    }
    let mut r = SettingsRow::new("settings/login", "Open at login");
    if let Some(crate::login::Status::NeedsApproval) = s.login.status {
        r = r.secondary("Approve Cyber in System Settings, under Login Items.");
    }
    r = r.control(sw, space::SWITCH_COLUMN);
    if let Some(sentence) = s.login.sw.error().map(|e| {
        format!(
            "Couldn't change Open at login: {}.",
            crate::login::why_sentence(&e.detail)
        )
    }) {
        r = r.below(
            row()
                .w_full()
                .gap(space::M)
                .center_y()
                .child(
                    field_error(t, "settings/login/error", &sentence)
                        .grow(1.0)
                        .min_w(0.0),
                )
                .child(
                    Button::new(t, "settings/login/retry", "Try again", Tier::Quiet)
                        .writes()
                        .compact()
                        .build()
                        .on_press(|s: &mut State| s.press_login()),
                ),
        );
    }
    r
}

fn agents(t: &Tokens, d: &SettingsData) -> El {
    let summary = summarize(&d.agents);
    if summary.is_empty() {
        let action = action_button(
            t,
            "settings/agents/setup",
            &Action::of("Set up Cyber", ActionKind::SetUpCyber),
            Tier::Secondary,
        );
        return state::block(
            t,
            "settings/agents",
            EmptyKind::FirstUse,
            Some(Preview::Rows(3)),
            "Agents appear here",
            Some("Cyber adds its hook to each agent it finds."),
            action,
            BlockSize::Full,
        );
    }
    let rows = summary
        .iter()
        .enumerate()
        .map(|(i, a)| agent_row(t, i, a))
        .collect();
    page().child(table(
        t,
        "settings/agents/table",
        &["Agent", "Profiles", "Hook", "Last session"],
        widths(&[0.0, 98.0, 162.0, 108.0], &[0.0, 82.0, 118.0, 90.0]),
        &[],
        rows,
    ))
}

fn agent_row(t: &Tokens, i: usize, a: &AgentSummary) -> TableRow {
    let r = TableRow::new(
        format!("settings/agent/{i}"),
        vec![
            Cell::name(a.name.clone()),
            Cell::plain(a.profiles_words()),
            Cell::marked(a.hook.clone(), a.mark()),
            Cell::plain(a.last_words()),
        ],
    );
    if !a.include.is_empty() {
        let entries = a.include.clone();
        let include = Button::new(
            t,
            format!("settings/agent/{i}/include"),
            "Include",
            Tier::Secondary,
        )
        .compact()
        .writes()
        .build()
        .on_press(move |s: &mut State| {
            s.include_folder(&entries);
        });
        return r.trailing(include, button_width("Include", Size::Compact));
    }
    if !a.fixable {
        return r;
    }
    let fix = Button::new(
        t,
        format!("settings/agent/{i}/fix"),
        a.verb,
        Tier::Secondary,
    )
    .compact()
    .writes()
    .build()
    .on_press(|s: &mut State, tx: &mut Tx| s.run_action(ActionKind::SetUpHooks, tx));
    r.trailing(fix, button_width(a.verb, Size::Compact))
}

pub(crate) fn input_box(t: &Tokens, width: f32, input: El) -> El {
    row()
        .w(width)
        .h(space::CONTROL)
        .px(space::M)
        .center_y()
        .radius(space::CORNER)
        .continuous_corners()
        .fill(t.well)
        .border(space::HAIRLINE, t.edge_strong)
        .focus_within_ring(space::FOCUS_WEIGHT, space::FOCUS_OFFSET, t.text)
        .child(input.w_full())
}

fn locked(input: El) -> El {
    match crate::ui::button::writes_off() {
        Some(why) => input.disabled(true).help(why),
        None => input,
    }
}

fn model_input(t: &Tokens, f: &Field) -> El {
    locked(input_box(
        t,
        model_w(),
        text_input(&f.edit, ty::MONO)
            .key("settings/model/input")
            .label("Model command")
            .color(t.text)
            .placeholder("claude -p", t.faint)
            .single_line()
            .on_edit(|s: &mut State| &mut s.fields.model.edit)
            .on_input_change(|s: &mut State, _| s.fields.model.error = None)
            .on_submit(|s: &mut State, _: &mut Tx| {
                s.commit_model();
            })
            .on_focus_change(|s: &mut State, focused: bool, _: &mut Tx| {
                if !focused {
                    s.commit_model();
                }
            }),
    ))
}

fn dream_input(t: &Tokens, f: &Field) -> El {
    locked(input_box(
        t,
        space::TIME_FIELD,
        text_input(&f.edit, ty::NUMBER)
            .key("settings/dream/input")
            .label("Nightly run time")
            .color(t.text)
            .placeholder("02:00", t.faint)
            .single_line()
            .on_edit(|s: &mut State| &mut s.fields.dream.edit)
            .on_input_change(|s: &mut State, _| s.fields.dream.error = None)
            .on_submit(|s: &mut State, _: &mut Tx| {
                s.commit_dream();
            })
            .on_focus_change(|s: &mut State, focused: bool, _: &mut Tx| {
                if !focused {
                    s.commit_dream();
                }
            }),
    ))
}

fn learning(t: &Tokens, s: &State) -> El {
    let mut model = SettingsRow::new("settings/model", "Model command")
        .secondary("The command the nightly run asks to read your sessions.")
        .control(model_input(t, &s.fields.model), model_w());
    if let Some(e) = &s.fields.model.error {
        model = model.below(field_error(t, "settings/model/error", e));
    }
    page().child(group(
        t,
        "settings/learning/model",
        "Model",
        vec![model],
        None,
    ))
}

fn schedule(t: &Tokens, s: &State, d: &SettingsData) -> El {
    let mut at = SettingsRow::new("settings/dream", "Runs at")
        .control(dream_input(t, &s.fields.dream), space::TIME_FIELD);
    if let Some(e) = &s.fields.dream.error {
        at = at.below(field_error(t, "settings/dream/error", e));
    } else if s.runner.is_running(crate::run::Job::ScheduleInstall) {
        at = at.below(
            row()
                .key("settings/dream/updating")
                .gap(space::S)
                .center_y()
                .child(spinner(t, t.muted, Size::Compact, false))
                .child(
                    text("Moving the nightly job to the new time.")
                        .font(ty::BODY)
                        .color(t.muted),
                ),
        );
    } else if s.schedule.failed.is_some() {
        at = at.below(
            row()
                .w_full()
                .gap(space::M)
                .center_y()
                .child(
                    field_error(t, "settings/dream/failed", SAVED_NOT_MOVED)
                        .grow(1.0)
                        .min_w(0.0),
                )
                .child(
                    Button::new(t, "settings/dream/retry", "Try again", Tier::Quiet)
                        .compact()
                        .writes()
                        .build()
                        .on_press(|s: &mut State| s.install_schedule()),
                ),
        );
    }
    let running = s.runner.is_running(crate::run::Job::Dream);
    let run = Button::new(t, "settings/run-now", "Run now", Tier::Secondary)
        .running(running)
        .writes()
        .build()
        .on_press(|s: &mut State| {
            s.start_dream();
        });
    let reads =
        SettingsRow::new("settings/ingest", "Reads new sessions").value(match d.ingest_minutes {
            1 => "Every minute".to_owned(),
            n => format!("Every {n} minutes"),
        });
    let now = SettingsRow::new("settings/run", "Nightly job")
        .control(run, button_width("Running", Size::Regular));
    page().child(group(
        t,
        "settings/schedule/nightly",
        "Nightly run",
        vec![at, reads, now],
        None,
    ))
}

fn copy_path(t: &Tokens, s: &State, path: &str) -> El {
    rune_kit::CopyButton::new(path)
        .icon(Icon::Copy.svg())
        .copied_icon(Icon::Done.svg())
        .copied_color(crate::ui::state::tone_color(t, crate::data::Tone::Ok))
        .icon_variant(rune_kit::IconButtonVariant::Ghost)
        .control_size(rune_kit::ControlSize::Small)
        .label("Copy the location")
        .copied_label("Copied")
        .help("Copy the location")
        .copied_help("Copied")
        .bind(&s.copy_home, |s: &mut State| &mut s.copy_home)
        .build(&t.kit())
        .key("settings/home/copy")
}

fn workspaces(t: &Tokens, d: &SettingsData) -> El {
    if d.workspaces.is_empty() {
        return group(
            t,
            "settings/advanced/workspaces",
            "Workspaces",
            vec![
                SettingsRow::new("settings/workspaces/none", "No workspace is set up yet")
                    .secondary("Your rules and each repository's rules work without one."),
            ],
            None,
        );
    }
    let rows = d
        .workspaces
        .iter()
        .enumerate()
        .map(|(i, w)| {
            let row = SettingsRow::new(format!("settings/workspace/{i}"), w.name.clone())
                .path(w.path.display().to_string());
            match w.state_words() {
                Some(words) => row.secondary(words),
                None => row,
            }
        })
        .collect();
    group(
        t,
        "settings/advanced/workspaces",
        "Workspaces",
        rows,
        Some("To remove one, delete its entry from config.toml by hand. The folder stays."),
    )
}

fn advanced(t: &Tokens, s: &State, d: &SettingsData) -> El {
    let size = match s.size {
        None => "Measuring\u{2026}".to_owned(),
        Some((_, None)) => "More than 200,000 files".to_owned(),
        Some((_, Some(n))) => bytes_text(n),
    };
    let free = d.free.map_or("Unknown".to_owned(), bytes_text);
    let config_path = format!("{}/config.toml", d.home);
    let config = if d.config_exists {
        let open = action_button(
            t,
            "settings/open-config",
            &Action::of("Open config", ActionKind::OpenConfig),
            Tier::Secondary,
        )
        .unwrap_or_else(el);
        let wide = value_width(&crate::ui::rows::middle_truncate(
            &config_path,
            crate::ui::rows::PATH_CHARS,
        )) + space::S
            + button_width("Open config", Size::Regular);
        SettingsRow::new("settings/config", "Settings file").control(
            row()
                .gap(space::S)
                .center_y()
                .child(path_text(t, &config_path))
                .child(open),
            wide,
        )
    } else {
        SettingsRow::new("settings/config", "Settings file").value("Not written yet")
    };
    let checks = Button::new(t, "settings/checks", "Run checks", Tier::Secondary)
        .writes()
        .build()
        .on_press(|s: &mut State| s.open_checks("settings/checks", false));
    page()
        .child(group(
            t,
            "settings/advanced/home",
            "Cyber's home",
            vec![
                SettingsRow::new("settings/home", "Location").control(
                    row()
                        .gap(space::XS)
                        .center_y()
                        .child(path_text(t, &d.home))
                        .child(copy_path(t, s, &d.home)),
                    value_width(&crate::ui::rows::middle_truncate(
                        &d.home,
                        crate::ui::rows::PATH_CHARS,
                    )) + space::XS
                        + space::COPY_BUTTON,
                ),
                SettingsRow::new("settings/size", "Size").value(size),
                SettingsRow::new("settings/free", "Free space").value(free),
                config,
            ],
            None,
        ))
        .child(workspaces(t, d))
        .child(group(
            t,
            "settings/advanced/checks",
            "Troubleshooting",
            vec![
                SettingsRow::new("settings/diagnostics", "Checks")
                    .control(checks, button_width("Run checks", Size::Regular)),
            ],
            None,
        ))
}
