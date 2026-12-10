//! Settings: a tile with the section list on the left, the chosen section filling the tile on
//! the right (desktop.md, Settings). The app only reads in this stage, so a control that would
//! write a key or run a command shows the setting as it is and a button that copies the
//! command; "Open in editor" only reads.

use rune::{El, ScrollSpec, Tx, col, el, row, text};

use crate::State;
use crate::data::{Fix, Tone};
use crate::home::{copier, copy_button};
use crate::settings::{AgentRow, SettingsData, SourceRow, bytes_text};
use crate::tokens::{Tokens, space};
use crate::ui::{console, power, ty};

/// The sections, in the design's order. Backup is not here: cyber has no backup yet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pane {
    #[default]
    General,
    Agents,
    Sources,
    Learning,
    Schedule,
    Instincts,
    Advanced,
}

impl Pane {
    pub const ALL: [Pane; 7] = [
        Pane::General,
        Pane::Agents,
        Pane::Sources,
        Pane::Learning,
        Pane::Schedule,
        Pane::Instincts,
        Pane::Advanced,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Pane::General => "General",
            Pane::Agents => "Agents",
            Pane::Sources => "Memory sources",
            Pane::Learning => "Learning",
            Pane::Schedule => "Schedule",
            Pane::Instincts => "Instincts, chips and skills",
            Pane::Advanced => "Advanced",
        }
    }

    fn slug(self) -> &'static str {
        match self {
            Pane::General => "general",
            Pane::Agents => "agents",
            Pane::Sources => "sources",
            Pane::Learning => "learning",
            Pane::Schedule => "schedule",
            Pane::Instincts => "instincts",
            Pane::Advanced => "advanced",
        }
    }

    /// The pane `delta` places on, stopping at either end.
    pub fn step(self, delta: isize) -> Pane {
        let i = Pane::ALL.iter().position(|p| *p == self).unwrap_or(0) as isize;
        Pane::ALL[(i + delta).clamp(0, Pane::ALL.len() as isize - 1) as usize]
    }
}

/// Settings' content: the loaded panes, or their shape while the first read is on its way.
pub fn screen(t: &Tokens, s: &State) -> El {
    let content = match &s.data {
        Some(d) => pane(t, s, &d.settings),
        None => skeleton(t, s.skeleton),
    };
    row()
        .key("settings")
        .w_full()
        .h_full()
        .gap(space::GAP)
        .child(list(t, s.pane))
        .child(
            console::panel(t)
                .key(format!("tile/settings/{}", s.pane.slug()))
                .grow(1.0)
                .min_w(0.0)
                .min_h(0.0)
                .gap(14.0)
                .child(console::panel_title(t, s.pane.label(), None, false))
                .child(
                    col()
                        .key("settings/content")
                        .w_full()
                        .grow(1.0)
                        .min_h(0.0)
                        .gap(10.0)
                        .scroll(ScrollSpec::default())
                        .child(content),
                ),
        )
}

/// The section list: one button per section in uppercase mono, the chosen one raised with the
/// bar on its leading edge. The accessible name is the section's words as written.
fn list(t: &Tokens, chosen: Pane) -> El {
    let rows = Pane::ALL.iter().map(|p| {
        let selected = *p == chosen;
        let target = *p;
        let mut r = row()
            .key(format!("settings/section/{}", p.slug()))
            .role("button")
            .label(p.label())
            .a11y_selected(selected)
            .focusable(true)
            .hit()
            .w_full()
            .h(36.0)
            .px(12.0)
            .center_y()
            .hover_fill(t.raised.alpha(0.5))
            .press_scale(0.99)
            .focus_ring(2.0, 0.0, t.bright)
            .on_press(move |s: &mut State| s.pane = target)
            .child(
                text(p.label().to_uppercase())
                    .font(ty::TITLE)
                    .color(if selected { t.text } else { t.muted })
                    .a11y_hidden(),
            );
        if selected {
            r = r
                .fill(t.raised)
                .border(1.0, t.edge_strong)
                .child(console::leading_bar(t));
        }
        r
    });
    console::panel(t)
        .key("settings/list")
        .role("list")
        .label("Settings sections")
        .w(252.0)
        .h_full()
        .gap(4.0)
        .children(rows)
}

/// Bars show only after the delay, so a quick read never flashes them.
fn skeleton(t: &Tokens, show: bool) -> El {
    let kit = t.kit();
    let bar = |w: f32| console::skeleton_bar(t, &kit, w, 14.0);
    let mut c = col().key("settings/skeleton").gap(18.0);
    if show {
        c = c.child(bar(180.0)).child(bar(260.0)).child(bar(220.0));
    }
    c
}

fn pane(t: &Tokens, s: &State, d: &SettingsData) -> El {
    match s.pane {
        Pane::General => general(t, s),
        Pane::Agents => agents(t, s, d),
        Pane::Sources => sources(t, s, d),
        Pane::Learning => learning(t, s, d),
        Pane::Schedule => schedule(t, s, d),
        Pane::Instincts => crate::instincts_view::pane(t, s, d),
        Pane::Advanced => advanced(t, s, d),
    }
}

// ------------------------------------------------------------------- panes

fn general(t: &Tokens, s: &State) -> El {
    let setup = Fix {
        label: "Run Welcome again".to_owned(),
        command: "cyber setup".to_owned(),
    };
    col()
        .gap(10.0)
        .child(line(
            t,
            "settings/appearance",
            "Appearance",
            Some("Follows the system"),
            None,
        ))
        .child(line(
            t,
            "settings/welcome",
            "Run Welcome again",
            Some("Walks through the first-run steps"),
            Some(copy_button(t, s, "settings/welcome/copy", &setup, false)),
        ))
}

fn agents(t: &Tokens, s: &State, d: &SettingsData) -> El {
    if d.agents.is_empty() {
        return empty(
            t,
            s,
            "settings/agents/empty",
            "No agents found",
            "Cyber adds its hook to each agent it finds.",
            Some(Fix {
                label: "Set Cyber up".to_owned(),
                command: "cyber setup".to_owned(),
            }),
        );
    }
    let rows = d
        .agents
        .iter()
        .enumerate()
        .map(|(i, a)| agent_line(t, s, i, a));
    col().gap(10.0).children(rows)
}

fn agent_line(t: &Tokens, s: &State, index: usize, a: &AgentRow) -> El {
    let dot = match a.tone {
        Tone::Ok => t.ok,
        Tone::Warn => t.warn,
        Tone::Bad => t.bad,
    };
    let place = a.folder.clone().unwrap_or_default();
    let last = a
        .last
        .clone()
        .unwrap_or_else(|| "Nothing delivered yet".to_owned());
    let detail = if place.is_empty() {
        format!("{} · {last}", a.state)
    } else {
        format!("{} · {place} · {last}", a.state)
    };
    let under = if place.is_empty() {
        last
    } else {
        format!("{place} · {last}")
    };
    let key = format!("settings/agent/{index}");
    let mut right = row()
        .gap(10.0)
        .center_y()
        .child(console::pill(t, &a.state, Some(dot)));
    if let Some(fix) = &a.fix {
        right = right.child(copy_button(t, s, &format!("{key}/copy"), fix, false));
    }
    console::inset(t)
        .key(key.clone())
        .role("group")
        .label(format!("{}: {detail}", a.name))
        .w_full()
        .child(
            row()
                .w_full()
                .center_y()
                .gap(12.0)
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(text(a.name.clone()).font(ty::LEAD).color(t.text).truncate())
                        .child(text(under).font(ty::BODY).color(t.muted).truncate()),
                )
                .child(right),
        )
}

fn sources(t: &Tokens, s: &State, d: &SettingsData) -> El {
    if d.sources.is_empty() {
        return empty(
            t,
            s,
            "settings/sources/empty",
            "No memory files found",
            "Rules an agent keeps show here, to read or leave.",
            None,
        );
    }
    col()
        .gap(10.0)
        .children(d.sources.iter().map(|r| source_line(t, s, r)))
}

fn source_line(t: &Tokens, s: &State, r: &SourceRow) -> El {
    let key = format!("settings/source/{}", r.id);
    let dot = if r.on { t.ok } else { t.faint };
    console::inset(t)
        .key(key.clone())
        .role("group")
        .label(format!("{}: {}", r.name, r.state))
        .w_full()
        .child(
            row()
                .w_full()
                .center_y()
                .gap(12.0)
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .child(text(r.name.clone()).font(ty::LEAD).color(t.text).truncate()),
                )
                .child(console::pill(t, &r.state, Some(dot)))
                .child(copy_button(t, s, &format!("{key}/copy"), &r.fix, false)),
        )
}

fn learning(t: &Tokens, s: &State, d: &SettingsData) -> El {
    let command = crate::home::auto_keep_command(d.auto_keep);
    let switch =
        power::auto_keep(t, d.auto_keep).on_press(copier("settings/auto-keep", command.clone()));
    let hint = if copied(s, "settings/auto-keep") {
        format!("Copied: {command}")
    } else {
        format!("To switch it, copy {command}")
    };
    let model = if d.model_command.is_empty() {
        "Not set".to_owned()
    } else {
        d.model_command.clone()
    };
    col()
        .gap(14.0)
        .child(
            row().w_full().center_y().gap(16.0).child(switch).child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(2.0)
                    .child(text("Automatic keeping").font(ty::LEAD).color(t.text))
                    .child(
                        text("Keep a rule that three sessions agree on, without asking")
                            .font(ty::BODY)
                            .color(t.muted),
                    )
                    .child(
                        text(hint)
                            .font(ty::MONO)
                            .color(t.muted)
                            .key("settings/auto-keep/hint"),
                    ),
            ),
        )
        .child(line(
            t,
            "settings/model",
            "Model command",
            Some(&model),
            None,
        ))
}

fn schedule(t: &Tokens, s: &State, d: &SettingsData) -> El {
    let run = Fix {
        label: "Run dreaming now".to_owned(),
        command: "cyber dream".to_owned(),
    };
    col()
        .gap(10.0)
        .child(line(
            t,
            "settings/nightly",
            "Nightly time",
            Some(&d.dream_at),
            None,
        ))
        .child(line(
            t,
            "settings/ingest",
            "Reads new sessions",
            Some(&format!("Every {} minutes", d.ingest_minutes)),
            None,
        ))
        .child(line(
            t,
            "settings/run-now",
            "Run now",
            Some("The nightly job, once, from a terminal"),
            Some(copy_button(t, s, "settings/run-now/copy", &run, true)),
        ))
        .child(
            text(
                "To change the time: cyber config set dream_at HH:MM, then cyber schedule install",
            )
            .font(ty::MONO)
            .color(t.muted),
        )
}

fn advanced(t: &Tokens, s: &State, d: &SettingsData) -> El {
    let size = match s.size {
        None => "Measuring\u{2026}".to_owned(),
        Some((_, None)) => "More than 200,000 files".to_owned(),
        Some((_, Some(n))) => bytes_text(n),
    };
    let free = d.free.map_or("Unknown".to_owned(), bytes_text);
    let doctor = Fix {
        label: "Copy diagnostics".to_owned(),
        command: "cyber doctor --json".to_owned(),
    };
    let path = d.config_path.clone();
    let open = console::button(t, "settings/open-config", "Open in editor", false).on_press(
        move |s: &mut State, _: &mut Tx| {
            if let Err(e) = rune::open_path(&path) {
                s.problem = Some(format!("Can't open config.toml: {e}"));
            }
        },
    );
    let mut config = line(
        t,
        "settings/config",
        "config.toml",
        Some(&if d.config_exists {
            format!("{}/config.toml", d.home)
        } else {
            "Not written yet".to_owned()
        }),
        d.config_exists.then_some(open),
    );
    if let Some(p) = &s.problem {
        config = col().gap(6.0).child(config).child(
            text(p.clone())
                .font(ty::BODY)
                .color(t.bad)
                .key("settings/problem"),
        );
    }
    col()
        .gap(10.0)
        .child(line(
            t,
            "settings/home",
            "Cyber's home",
            Some(&d.home),
            None,
        ))
        .child(line(t, "settings/size", "Size", Some(&size), None))
        .child(line(t, "settings/free", "Free space", Some(&free), None))
        .child(config)
        .child(line(
            t,
            "settings/diagnostics",
            "Diagnostics",
            Some("cyber doctor --json, with nothing secret in it"),
            Some(copy_button(
                t,
                s,
                "settings/diagnostics/copy",
                &doctor,
                false,
            )),
        ))
}

// ----------------------------------------------------------------- pieces

pub(crate) fn copied(s: &State, key: &str) -> bool {
    s.copied
        .as_ref()
        .is_some_and(|(k, at)| k == key && at.elapsed().as_secs_f64() < crate::home::COPIED_FOR)
}

/// A setting: its name, its value under it, and an action on the right.
pub(crate) fn line(
    t: &Tokens,
    key: &str,
    title: &str,
    detail: Option<&str>,
    right: Option<El>,
) -> El {
    let mut left = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(text(title.to_owned()).font(ty::LEAD).color(t.text));
    if let Some(d) = detail {
        left = left.child(text(d.to_owned()).font(ty::BODY).color(t.muted));
    }
    let mut r = row()
        .key(key.to_owned())
        .role("group")
        .label(match detail {
            Some(d) => format!("{title}: {d}"),
            None => title.to_owned(),
        })
        .w_full()
        .center_y()
        .gap(12.0)
        .child(left);
    if let Some(right) = right {
        r = r.child(right);
    }
    r
}

/// A pane with nothing in it keeps its frame: a faint preview of a row, a plain headline, one
/// sentence, and the one action that does the job.
pub(crate) fn empty(
    t: &Tokens,
    s: &State,
    key: &str,
    headline: &str,
    sentence: &str,
    fix: Option<Fix>,
) -> El {
    let bar = |w: f32| el().w(w).h(6.0).fill(t.skeleton);
    let mut c = col()
        .key(key.to_owned())
        .w_full()
        .py(24.0)
        .center()
        .gap(10.0)
        .child(
            el().w(220.0)
                .h(52.0)
                .border(1.0, t.edge)
                .padding(12.0)
                .gap(8.0)
                .child(bar(120.0))
                .child(bar(72.0)),
        )
        .child(text(headline.to_owned()).font(ty::LEAD).color(t.text))
        .child(text(sentence.to_owned()).font(ty::BODY).color(t.muted));
    if let Some(fix) = fix {
        c = c.child(copy_button(t, s, &format!("{key}/copy"), &fix, true));
    }
    c
}
