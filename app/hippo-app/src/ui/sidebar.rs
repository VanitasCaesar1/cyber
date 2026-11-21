//! What the old sidebar's rows kept: the shelves' tally, settling and
//! snoozing a row, and a row's hover controls, which Fleet's rows use.
//! The sidebar itself is gone since 0.8.5: the top bar holds the sections
//! (docs/designs/app-header.md).

use std::rc::Rc;

use gpui::{Context, Role, Window, div, prelude::*};
use hippo_view::fleet::{self, Row, Shelf, State};
use time::OffsetDateTime;

use super::Shell;
use super::kit::{self, Status};
use super::popover::{Hang, Pick, Pop};
use super::theme::Look;
use crate::shelving::{self, Marks, Shelves};

/// Below this window width a view takes its narrow layout.
pub const NARROW: f32 = 900.;

/// The non-empty shelves in order, each with its rows.
pub type ShelfRows = Vec<(Shelf, Vec<Row>)>;

/// What the rows' hover controls keep (Fleet's rows; there is no sidebar
/// since 0.8.5, docs/designs/app-header.md).
#[derive(Default)]
pub struct SidebarUi {
    /// The row under the pointer: its Settle and Snooze show.
    pub hover: Option<String>,
    /// The shelves as the pointer found them: while it is over the list,
    /// a live refresh does not move rows.
    pub frozen: Option<Vec<(Shelf, Vec<String>)>>,
    /// The snooze menu opens upward: its clock was too near the window's
    /// foot for it to fit below.
    pub snooze_up: bool,
}

/// A row's status glyph and word, and its detail (`49m`, `6m`, `11:37`).
pub fn row_status(row: &Row, now: OffsetDateTime) -> Option<(Status, Option<String>)> {
    let since = |t: OffsetDateTime| fleet::span((now - t).whole_seconds().max(0));
    match &row.state {
        State::Live => Some((Status::Working, row.started.map(since))),
        State::Quiet { .. } if row.call.is_some() => {
            Some((Status::Working, row.started.map(since)))
        }
        State::Waiting { at, plan, .. } => Some((
            if *plan {
                Status::Approval
            } else {
                Status::Input
            },
            Some(since(*at)),
        )),
        State::Stopped {
            carried_on: false, ..
        } => Some((Status::Limited, None)),
        State::Interrupted { at, .. } => Some((Status::Interrupted, Some(kit::hm(*at)))),
        _ => None,
    }
}

/// A pull request's number from its address (`…/pull/148` → `148`).
pub fn pr_number(url: &str) -> Option<&str> {
    let n = url.trim_end_matches('/').rsplit('/').next()?;
    (!n.is_empty() && n.chars().all(|c| c.is_ascii_digit())).then_some(n)
}

impl Shell {
    /// The person's marks (opened, settled by hand, snoozed) and the clock:
    /// the one input every shelf and count reads.
    pub(crate) fn marks(&self) -> Marks<'_> {
        Marks {
            opened: &self.reach.opened,
            settled: &self.reach.settled,
            snoozed: &self.reach.snoozed,
            now: OffsetDateTime::now_utc().unix_timestamp(),
        }
    }

    /// The shelves as the fleet has them now.
    fn shelves_live(&self) -> (ShelfRows, Vec<(Row, i64)>) {
        let Some(f) = self.loaded.as_ref().and_then(|l| l.fleet.as_ref()) else {
            return (Vec::new(), Vec::new());
        };
        let s = Shelves::of(f, &self.marks());
        (
            s.shelves
                .iter()
                .filter(|(_, rows)| !rows.is_empty())
                .map(|(k, rows)| (*k, rows.iter().map(|r| (*r).clone()).collect()))
                .collect(),
            s.snoozed.iter().map(|(r, t)| ((*r).clone(), *t)).collect(),
        )
    }

    /// The person's own change shows at once, even under the pointer.
    fn refreeze(&mut self) {
        if self.sidebar.frozen.is_some() {
            let live = self.shelves_live().0;
            self.sidebar.frozen = Some(shelving::snapshot(&live, |r: &Row| r.id.as_str()));
        }
    }

    /// Settles (or un-settles) session `id` by hand.
    pub(crate) fn settle(&mut self, id: &str, settled: bool) {
        let now = OffsetDateTime::now_utc().unix_timestamp();
        let next = crate::prefs::mark_settled(&self.reach.settled, id, settled, now);
        self.reach.settled = next.clone();
        self.save_pref(|p| p.settled_sessions = next);
        self.refreeze();
    }

    /// Snoozes session `id` until `until` (Unix seconds), or wakes it.
    pub(crate) fn snooze(&mut self, id: &str, until: Option<i64>) {
        let now = OffsetDateTime::now_utc().unix_timestamp();
        let next = crate::prefs::mark_snoozed(&self.reach.snoozed, id, until, now);
        self.reach.snoozed = next.clone();
        self.save_pref(|p| p.snoozed_sessions = next);
        self.refreeze();
    }

    /// After a fleet read: a snoozed session that now needs the person
    /// wakes for good, and snoozes already past are dropped.
    pub(crate) fn wake_snoozes(&mut self) {
        let Some(f) = self.loaded.as_ref().and_then(|l| l.fleet.as_ref()) else {
            return;
        };
        let marks = self.marks();
        let now = marks.now;
        let woken = crate::shelving::woken(f, &marks);
        let past = self.reach.snoozed.values().any(|s| s.until <= now);
        if woken.is_empty() && !past {
            return;
        }
        let mut next = self.reach.snoozed.clone();
        next.retain(|id, s| s.until > now && !woken.contains(id));
        self.reach.snoozed = next.clone();
        self.save_pref(|p| p.snoozed_sessions = next);
    }

    fn row_hovered(&self, id: &str) -> bool {
        self.sidebar.hover.as_deref() == Some(id) || self.pop_is(&Pop::Snooze(id.to_owned()))
    }

    /// Keeps [`SidebarUi::hover`] on the row under the pointer.
    fn hover_listener(
        &self,
        id: &str,
        cx: &mut Context<Self>,
    ) -> impl Fn(&bool, &mut Window, &mut gpui::App) + 'static {
        let id = id.to_owned();
        cx.listener(move |this, hovered: &bool, _, cx| {
            let was = this.sidebar.hover.clone();
            if *hovered {
                this.sidebar.hover = Some(id.clone());
            } else if this.sidebar.hover.as_deref() == Some(id.as_str()) {
                this.sidebar.hover = None;
            }
            if was != this.sidebar.hover {
                cx.notify();
            }
        })
    }

    /// A row control (T3 Code's): a 20-high ghost button in the
    /// muted colour, the text colour under the pointer, with a tooltip. A
    /// click on it never opens the row.
    fn row_control(
        look: &Look,
        id: String,
        word: &'static str,
        tip: &'static str,
    ) -> gpui::Stateful<gpui::Div> {
        div()
            .id(gpui::ElementId::Name(id.into()))
            .role(Role::Button)
            .aria_label(tip)
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(look.px(4.))
            .h(look.px(20.))
            .px(look.px(6.))
            .rounded(look.px(3.))
            .cursor_pointer()
            .font_family(kit::MONO)
            .text_size(look.text(10.5))
            .text_color(look.c.text_muted)
            .hover(|h| h.bg(look.c.hover).text_color(look.c.text))
            .active(|a| a.bg(look.c.raised))
            .child(word.to_uppercase())
            .tooltip(super::tooltip::Tooltip::text(tip))
    }

    /// Snooze (with its menu) and Settle, as `controls` allows.
    fn row_controls(
        &self,
        look: &Look,
        id: &str,
        controls: shelving::Controls,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let menu_open = self.pop_is(&Pop::Snooze(id.to_owned()));
        let (a, b) = (id.to_owned(), id.to_owned());
        let snooze = controls.snooze.then(|| {
            Self::row_control(
                look,
                format!("snooze-{id}"),
                "Snooze",
                "Snooze: hide it until later",
            )
            .when(menu_open, |d| d.bg(look.c.raised))
            .on_click(cx.listener(move |this, e: &gpui::ClickEvent, window, cx| {
                cx.stop_propagation();
                let at = e.position();
                this.sidebar.snooze_up =
                    f32::from(window.viewport_size().height) - f32::from(at.y) < 220.;
                this.toggle_pop(Pop::Snooze(a.clone()));
                cx.notify();
            }))
        });
        let settle = controls.settle.then(|| {
            Self::row_control(
                look,
                format!("settle-{id}"),
                "Settle",
                "Settle: move it to Settled",
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.settle(&b, true);
                this.sidebar.hover = None;
                cx.notify();
            }))
        });
        div()
            .id(gpui::ElementId::Name(format!("controls-{id}").into()))
            .relative()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(look.px(2.))
            // A click between the two buttons does not open the row either.
            .on_click(|_, _, cx| cx.stop_propagation())
            .children(snooze)
            .children(settle)
            .when(menu_open, |d| d.child(self.snooze_menu(look, id, cx)))
    }

    /// The snooze choices (T3 Code's menu): `In 1 hour  19:47` and the rest,
    /// under the clock.
    fn snooze_menu(&self, look: &Look, id: &str, cx: &mut Context<Self>) -> impl IntoElement {
        let now = OffsetDateTime::now_utc();
        let items: Vec<gpui::AnyElement> = shelving::presets(now, super::status::local_offset())
            .into_iter()
            .enumerate()
            .map(|(i, p)| {
                let (id2, until) = (id.to_owned(), p.until.unix_timestamp());
                let row = div()
                    .id(("snooze-choice", i))
                    .role(Role::MenuItem)
                    .aria_label(format!("{} {}", p.label, p.when))
                    .flex()
                    .items_center()
                    .gap(look.px(16.))
                    .h(look.px(28.))
                    .px(look.px(8.))
                    .rounded(look.px(6.))
                    .cursor_pointer()
                    .text_size(look.text(13.))
                    .text_color(look.c.text)
                    .hover(|h| h.bg(look.c.hover))
                    .active(|a| a.bg(look.c.raised))
                    .child(div().flex_1().child(p.label))
                    .child(
                        div()
                            .text_size(look.text(12.))
                            .text_color(look.c.faint)
                            .child(p.when),
                    );
                let pick: Pick = Rc::new(move |this, _, _| {
                    this.snooze(&id2, Some(until));
                    this.sidebar.hover = None;
                });
                self.pop_row(i, row, look.c.hover, pick, cx)
                    .into_any_element()
            })
            .collect();
        // Below the clock, or above it near the window's foot (T3 Code's
        // menu flips the same way).
        self.popover(
            look,
            if self.sidebar.snooze_up {
                Hang::AboveEnd
            } else {
                Hang::BelowEnd
            },
            div()
                .id("snooze-menu")
                .min_w(look.px(200.))
                .p(look.px(4.))
                .rounded(look.px(10.))
                .bg(look.c.surface)
                .border(look.fixed(1.))
                .border_color(look.c.border)
                .shadow_lg()
                .flex()
                .flex_col()
                .child(
                    div()
                        .px(look.px(8.))
                        .pt(look.px(4.))
                        .pb(look.px(2.))
                        .text_size(look.text(12.))
                        .text_color(look.c.faint)
                        .child("Snooze until"),
                )
                .children(items),
            cx,
        )
    }

    /// Under the pointer, a Rows row's Snooze and Settle (or Un-settle,
    /// Wake now) take its state's place; `None` when the row is not
    /// hovered or has none.
    pub(super) fn row_hover_controls(
        &self,
        look: &Look,
        r: &Row,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        if !self.row_hovered(&r.id) {
            return None;
        }
        let c = shelving::controls(self.marks().place(r));
        let id = r.id.clone();
        if c.settle || c.snooze {
            Some(self.row_controls(look, &r.id, c, cx).into_any_element())
        } else if c.wake {
            Some(
                Self::row_control(
                    look,
                    format!("wake-{}", r.id),
                    "Wake",
                    "Wake now: back on its shelf",
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.snooze(&id, None);
                    this.sidebar.hover = None;
                    cx.notify();
                }))
                .into_any_element(),
            )
        } else if c.unsettle {
            Some(
                Self::row_control(
                    look,
                    format!("unsettle-{}", r.id),
                    "Un-settle",
                    "Un-settle: back to To review",
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.settle(&id, false);
                    this.sidebar.hover = None;
                    cx.notify();
                }))
                .into_any_element(),
            )
        } else {
            None
        }
    }

    /// Keeps the hovered row for [`Shell::row_hover_controls`].
    pub(super) fn row_hover(
        &self,
        id: &str,
        cx: &mut Context<Self>,
    ) -> impl Fn(&bool, &mut Window, &mut gpui::App) + 'static {
        self.hover_listener(id, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pull_request_number_comes_from_its_address() {
        assert_eq!(pr_number("https://github.com/o/r/pull/148"), Some("148"));
        assert_eq!(pr_number("https://github.com/o/r/pull/7/"), Some("7"));
        assert_eq!(pr_number("https://github.com/o/r/pulls"), None);
    }
}
