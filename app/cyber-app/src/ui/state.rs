use std::time::Instant;

use rune::{Color, El, Shape, canvas_with, col, el, row, text};

use super::error::{self, AppError, Level, Presentation, Tone};
use super::ty;
use crate::tokens::{Tokens, motion, space};

#[derive(Clone, Debug)]
pub enum Loadable<T> {
    Loading { since: Instant },
    Ready(T),
    Empty(EmptyKind),
    Failed(AppError),
    Stale(T, AppError),
}

impl<T> From<Option<T>> for Loadable<T> {
    fn from(d: Option<T>) -> Loadable<T> {
        match d {
            Some(d) => Loadable::Ready(d),
            None => Loadable::loading(),
        }
    }
}

impl<T> Loadable<T> {
    pub fn loading() -> Loadable<T> {
        Loadable::Loading {
            since: Instant::now(),
        }
    }

    pub fn data(&self) -> Option<&T> {
        match self {
            Loadable::Ready(d) | Loadable::Stale(d, _) => Some(d),
            _ => None,
        }
    }

    pub fn data_mut(&mut self) -> Option<&mut T> {
        match self {
            Loadable::Ready(d) | Loadable::Stale(d, _) => Some(d),
            _ => None,
        }
    }

    pub fn error(&self) -> Option<&AppError> {
        match self {
            Loadable::Failed(e) | Loadable::Stale(_, e) => Some(e),
            _ => None,
        }
    }

    pub fn skeleton_at(&self, now: Instant) -> bool {
        match self {
            Loadable::Loading { since } => {
                now.saturating_duration_since(*since).as_secs_f32() >= motion::SKELETON_AFTER
            }
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EmptyKind {
    FirstUse,
    Cleared,
    NoResults,
    Waiting,
    NotAllowed,
    NotHereYet,
    Error(Level),
}

impl EmptyKind {
    pub fn is_error(self) -> bool {
        matches!(self, EmptyKind::Error(_))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preview {
    Blocks,
    Cards,
    Chips,
    Rows(usize),
    Results,
    Sheet,
    Notes,
}

pub const PREVIEW_INK: f32 = 0.45;

impl Preview {
    pub fn row_count(self) -> usize {
        match self {
            Preview::Rows(n) => n.clamp(1, 5),
            _ => 0,
        }
    }

    pub fn size(self) -> (f32, f32) {
        match self {
            Preview::Blocks => (224.0, 84.0),
            Preview::Cards => (200.0, 64.0),
            Preview::Chips => (200.0, 64.0),
            Preview::Rows(_) => (210.0, self.row_count() as f32 * 36.0),
            Preview::Results => (210.0, 3.0 * 40.0),
            Preview::Sheet => (210.0, 128.0),
            Preview::Notes => (200.0, 76.0),
        }
    }
}

pub fn preview(t: &Tokens, which: Preview) -> El {
    let (w, h) = which.size();
    let body = match which {
        Preview::Blocks => blocks(t),
        Preview::Cards => cards(t),
        Preview::Chips => chips(t),
        Preview::Rows(_) => rows(t, which.row_count()),
        Preview::Results => results(t),
        Preview::Sheet => sheet(t),
        Preview::Notes => notes(t),
    };
    body.size(w, h)
        .opacity(PREVIEW_INK)
        .mask_fade_y(0.0, 0.55)
        .a11y_hidden()
}

fn bar(c: Color, w: f32) -> El {
    el().w(w).h(space::BAR_H).radius(space::BAR_H / 2.0).fill(c)
}

fn blocks(t: &Tokens) -> El {
    let (faces, edge) = (t.block, t.edge_strong);
    canvas_with(move |_, _| {
        let mut s = Shape::new();
        for (i, h) in [30.0_f32, 46.0, 22.0].into_iter().enumerate() {
            let (x, base) = (i as f32 * 80.0, 52.0);
            let top = base - h;
            let (l, m, r) = (x, x + 32.0, x + 64.0);
            let up = [[m, top], [r, top + 16.0], [m, top + 32.0], [l, top + 16.0]];
            let left = [
                [l, top + 16.0],
                [m, top + 32.0],
                [m, top + 32.0 + h],
                [l, top + 16.0 + h],
            ];
            let right = [
                [m, top + 32.0],
                [r, top + 16.0],
                [r, top + 16.0 + h],
                [m, top + 32.0 + h],
            ];
            s = s
                .fill(up, faces[0])
                .fill(left, faces[1])
                .fill(right, faces[2]);
            s = s.stroke(up.to_vec(), 1.0, edge);
        }
        s
    })
}

fn chips(t: &Tokens) -> El {
    let socket = |name: f32, meter: f32| {
        col()
            .w(CHIP_W)
            .h_full()
            .padding(space::S)
            .gap(space::SNUG)
            .radius(space::CORNER)
            .continuous_corners()
            .fill(t.raised)
            .child(
                row()
                    .gap(space::SNUG)
                    .center_y()
                    .child(el().size(10.0, 10.0).radius(3.0).border(1.0, t.edge_strong))
                    .child(bar(t.muted, name)),
            )
            .child(el().grow(1.0))
            .child(bar(t.edge_strong, meter))
    };
    row()
        .w_full()
        .h_full()
        .gap(space::S)
        .child(socket(28.0, 44.0))
        .child(socket(36.0, 20.0))
        .child(socket(24.0, 32.0))
}

const CHIP_W: f32 = 61.0;

fn cards(t: &Tokens) -> El {
    let card = |label: f32, number: f32| {
        col()
            .w(CHIP_W)
            .h_full()
            .padding(space::S)
            .radius(space::CORNER)
            .continuous_corners()
            .fill(t.raised)
            .child(bar(t.muted, label))
            .child(el().grow(1.0))
            .child(el().w(number).h(space::M).radius(space::XS).fill(t.text))
    };
    row()
        .w_full()
        .h_full()
        .gap(space::S)
        .child(card(36.0, 14.0))
        .child(card(28.0, 22.0))
        .child(card(40.0, 10.0))
}

fn notes(t: &Tokens) -> El {
    let page = |title: f32, lines: [f32; 3]| {
        let mut body = col()
            .w(CHIP_W)
            .h_full()
            .padding(space::S)
            .gap(space::SNUG)
            .radius(space::CORNER)
            .continuous_corners()
            .fill(t.raised)
            .border(1.0, t.edge)
            .child(bar(t.muted, title))
            .child(el().h(space::XS));
        for w in lines {
            body = body.child(bar(t.edge_strong, w));
        }
        body
    };
    row()
        .w_full()
        .h_full()
        .gap(space::S)
        .child(page(30.0, [44.0, 36.0, 40.0]))
        .child(page(38.0, [40.0, 44.0, 24.0]))
        .child(page(26.0, [36.0, 42.0, 30.0]))
}

fn rows(t: &Tokens, n: usize) -> El {
    let mut out = col().w_full();
    for _ in 0..n {
        out = out.child(
            row()
                .w_full()
                .h(space::TITLE_ROW)
                .center_y()
                .border_sides([0.0, 0.0, 1.0, 0.0], t.edge_strong)
                .child(
                    col()
                        .gap(space::XS)
                        .grow(1.0)
                        .child(bar(t.muted, 90.0))
                        .child(bar(t.edge_strong, 60.0)),
                )
                .child(el().size(28.0, 16.0).radius(8.0).border(1.0, t.edge_strong)),
        );
    }
    out
}

fn results(t: &Tokens) -> El {
    let mut out = col().w_full();
    for i in 0..3 {
        let mut r = row()
            .w_full()
            .h(space::SHEET_TITLE_ROW)
            .px(space::M)
            .gap(space::M)
            .center_y()
            .child(
                col()
                    .gap(space::XS)
                    .child(bar(t.muted, 110.0 - i as f32 * 20.0))
                    .child(bar(t.edge_strong, 130.0)),
            );
        if i == 0 {
            r = r.radius(space::CORNER).continuous_corners().fill(t.raised);
        }
        out = out.child(r);
    }
    out
}

fn sheet(t: &Tokens) -> El {
    col()
        .radius(space::CORNER_PANEL)
        .continuous_corners()
        .fill(t.frame)
        .border(1.0, t.edge_strong)
        .child(
            row()
                .w_full()
                .h(space::SWITCH_ROW)
                .px(space::M)
                .center_y()
                .child(bar(t.muted, 80.0)),
        )
        .child(el().w_full().h(space::HAIRLINE).fill(t.edge_strong))
        .child(
            col()
                .padding(space::M)
                .gap(space::S)
                .child(bar(t.edge_strong, 160.0))
                .child(bar(t.edge_strong, 130.0))
                .child(bar(t.edge_strong, 150.0)),
        )
        .child(el().grow(1.0))
        .child(
            row()
                .w_full()
                .px(space::M)
                .pb(space::M)
                .gap(space::S)
                .child(el().grow(1.0))
                .child(
                    el().size(52.0, 20.0)
                        .radius(space::CORNER)
                        .border(1.0, t.edge_strong),
                )
                .child(el().size(52.0, 20.0).radius(space::CORNER).fill(t.muted)),
        )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockSize {
    Full,
    Compact,
}

pub fn headline_words(headline: &str) -> usize {
    headline.split_whitespace().count()
}

#[allow(clippy::too_many_arguments)]
pub fn block(
    t: &Tokens,
    key: &str,
    kind: EmptyKind,
    picture: Option<Preview>,
    headline: &str,
    sentence: Option<&str>,
    action: Option<El>,
    size: BlockSize,
) -> El {
    block_marked(
        t, key, kind, picture, headline, sentence, action, size, None,
    )
}

pub fn error_block(
    t: &Tokens,
    key: &str,
    p: &Presentation,
    action: Option<El>,
    size: BlockSize,
) -> El {
    block_marked(
        t,
        key,
        EmptyKind::Error(p.level),
        None,
        &p.headline,
        Some(&p.sentence),
        action,
        size,
        Some(p.tone),
    )
}

const SENTENCE_W: f32 = 360.0;

#[allow(clippy::too_many_arguments)]
fn block_marked(
    t: &Tokens,
    key: &str,
    kind: EmptyKind,
    picture: Option<Preview>,
    headline: &str,
    sentence: Option<&str>,
    action: Option<El>,
    size: BlockSize,
    mark: Option<Tone>,
) -> El {
    let role = if kind.is_error() { "alert" } else { "group" };
    let key = format!("state/{key}");
    let mut head = row().gap(space::S).center_y();
    if let (Some(tone), BlockSize::Compact) = (mark, size) {
        head = head.child(mark_on_line(t, tone));
    }
    match size {
        BlockSize::Compact => {
            let name = match sentence {
                Some(s) => format!("{headline}. {s}"),
                None => headline.to_owned(),
            };
            let mut out = match picture {
                Some(_) => col().items_start().gap(space::XS).max_w(SENTENCE_W),
                None => col()
                    .key(key.clone())
                    .role(role)
                    .label(name.clone())
                    .w_full()
                    .h_full()
                    .center()
                    .gap(space::XS)
                    .py(space::S),
            }
            .child(
                head.child(
                    text(headline.to_owned())
                        .font(ty::TITLE)
                        .color(t.text)
                        .a11y_hidden(),
                ),
            );
            if let Some(s) = sentence {
                out = out.child(
                    text(s.to_owned())
                        .font(ty::BODY)
                        .color(t.muted)
                        .align(if picture.is_some() {
                            rune::Align::Start
                        } else {
                            rune::Align::Center
                        })
                        .wrap()
                        .max_w(SENTENCE_W)
                        .a11y_hidden(),
                );
            }
            if let Some(a) = action {
                out = out.child(el().h(space::XS)).child(a);
            }
            match picture {
                Some(p) => row()
                    .key(key.clone())
                    .role(role)
                    .label(name)
                    .w_full()
                    .h_full()
                    .center()
                    .gap(space::XL)
                    .child(preview(t, p))
                    .child(out),
                None => out,
            }
        }
        BlockSize::Full => {
            let mut out = col()
                .key(key.clone())
                .role(role)
                .label(match sentence {
                    Some(s) => format!("{headline}. {s}"),
                    None => headline.to_owned(),
                })
                .w_full()
                .h_full()
                .center()
                .gap(space::L);
            out = out.child(match (picture, mark) {
                (Some(p), _) => {
                    let (_, h) = p.size();
                    col().h(h + space::XL).center().child(preview(t, p))
                }
                (None, Some(tone)) => mark_sized(t, tone, space::XL),
                (None, None) => el().h(0.0),
            });
            let mut words = col()
                .items_center()
                .w_full()
                .px(space::L)
                .gap(space::S)
                .child(
                    head.max_w(SENTENCE_W).child(
                        text(headline.to_owned())
                            .font(ty::ITEM)
                            .color(t.text)
                            .align(rune::Align::Center)
                            .wrap()
                            .min_w(0.0)
                            .shrink()
                            .a11y_hidden(),
                    ),
                );
            if let Some(s) = sentence {
                words = words.child(
                    text(s.to_owned())
                        .font(ty::BODY)
                        .color(t.muted)
                        .align(rune::Align::Center)
                        .wrap()
                        .max_w(SENTENCE_W)
                        .a11y_hidden(),
                );
            }
            out = out.child(words);
            if let Some(a) = action {
                out = out.child(a);
            }
            out
        }
    }
}

pub fn notice(t: &Tokens, key: &str, tone: Tone, sentence: &str, action: Option<El>) -> El {
    let mut r = row()
        .key(key.to_owned())
        .role(if tone == Tone::Bad { "alert" } else { "status" })
        .label(sentence.to_owned())
        .w_full()
        .gap(space::M)
        .px(space::L)
        .py(space::S)
        .border_sides([1.0, 0.0, 1.0, 0.0], t.edge)
        .child(mark_on_line(t, tone))
        .child(
            text(sentence.to_owned())
                .font(ty::BODY)
                .color(t.text)
                .wrap()
                .grow(1.0)
                .min_w(0.0)
                .a11y_hidden(),
        );
    if let Some(a) = action {
        r = r.center_y().child(a);
    }
    r
}

#[derive(Clone, Copy, Debug)]
pub struct Marks {
    ok: Color,
    warn: Color,
    bad: Color,
}

impl Marks {
    pub const fn new(ok: Color, warn: Color, bad: Color) -> Marks {
        Marks { ok, warn, bad }
    }
}

pub(crate) fn tone_color(t: &Tokens, tone: Tone) -> Color {
    match tone {
        Tone::Ok => t.marks.ok,
        Tone::Warn => t.marks.warn,
        Tone::Bad => t.marks.bad,
    }
}

#[cfg(test)]
pub(crate) fn mark_colors(t: &Tokens) -> [(&'static str, Color); 3] {
    [
        ("ok", t.marks.ok),
        ("warn", t.marks.warn),
        ("bad", t.marks.bad),
    ]
}

pub fn dot(t: &Tokens, tone: Tone) -> El {
    el().size(6.0, 6.0)
        .radius(3.0)
        .fill(tone_color(t, tone))
        .a11y_hidden()
}

pub fn mark(t: &Tokens, tone: Tone) -> El {
    mark_sized(t, tone, space::MARK)
}

pub fn mark_sized(t: &Tokens, tone: Tone, size: f32) -> El {
    let glyph = match tone {
        Tone::Ok => super::icons::Icon::Done,
        Tone::Warn => super::icons::Icon::Warning,
        Tone::Bad => super::icons::Icon::Failed,
    };
    super::icons::icon(glyph, tone_color(t, tone), size)
}

pub fn mark_on_line(t: &Tokens, tone: Tone) -> El {
    el().h(space::MARK_LINE).center_y().child(mark(t, tone))
}

pub fn dot_of(t: &Tokens, tone: Option<Tone>) -> El {
    match tone {
        Some(tone) => dot(t, tone),
        None => el().size(6.0, 6.0).radius(3.0).fill(t.faint).a11y_hidden(),
    }
}

pub fn ring(t: &Tokens, tone: Tone, e: El) -> El {
    e.border(space::FOCUS_WEIGHT, tone_color(t, tone))
}

pub fn part<T>(
    t: &Tokens,
    key: &str,
    r: &Result<T, AppError>,
    act: impl Fn(&Presentation) -> Option<El>,
    ready: impl Fn(&T) -> El,
) -> El {
    match r {
        Ok(d) => ready(d),
        Err(e) => {
            let p = error::presentation(e);
            let action = act(&p);
            error_block(t, key, &p, action, BlockSize::Full)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Blank,
    Skeleton,
    Ready,
    Empty(EmptyKind),
    Failed,
    Stale,
}

pub fn stage<T>(l: &Loadable<T>, now: Instant) -> Stage {
    match l {
        Loadable::Loading { .. } if l.skeleton_at(now) => Stage::Skeleton,
        Loadable::Loading { .. } => Stage::Blank,
        Loadable::Ready(_) => Stage::Ready,
        Loadable::Empty(k) => Stage::Empty(*k),
        Loadable::Failed(_) => Stage::Failed,
        Loadable::Stale(..) => Stage::Stale,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn view<T>(
    t: &Tokens,
    key: &str,
    l: &Loadable<T>,
    now: Instant,
    skeleton: impl Fn() -> El,
    empty: impl Fn(EmptyKind) -> El,
    act: impl Fn(&Presentation) -> Option<El>,
    ready: impl Fn(&T) -> El,
) -> El {
    match (stage(l, now), l) {
        (Stage::Blank, _) => el().key(key.to_owned()).grow(1.0),
        (Stage::Skeleton, _) => skeleton(),
        (Stage::Empty(k), _) => empty(k),
        (_, Loadable::Failed(e)) => {
            let p = error::presentation(e);
            let action = act(&p);
            error_block(t, key, &p, action, BlockSize::Full)
        }
        (_, Loadable::Stale(d, e)) => {
            let p = error::presentation(e);
            let action = act(&p);
            col()
                .key(key.to_owned())
                .w_full()
                .gap(space::L)
                .child(notice(
                    t,
                    &format!("{key}/notice"),
                    p.tone,
                    &p.sentence,
                    action,
                ))
                .child(ready(d))
        }
        (_, Loadable::Ready(d)) => ready(d),
        _ => el().key(key.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::error::ErrorCode;
    use std::time::Duration;

    #[test]
    fn a_skeleton_shows_only_after_200_ms_of_loading() {
        let l: Loadable<u8> = Loadable::loading();
        let Loadable::Loading { since } = l else {
            unreachable!()
        };
        assert!(!l.skeleton_at(since));
        assert!(!l.skeleton_at(since + Duration::from_millis(199)));
        assert!(l.skeleton_at(since + Duration::from_millis(200)));
        assert!(!Loadable::Ready(1).skeleton_at(since + Duration::from_secs(9)));
        assert!(!Loadable::<u8>::Empty(EmptyKind::Cleared).skeleton_at(since));
    }

    #[test]
    fn stale_data_is_drawn_and_its_error_is_said() {
        let e = AppError::new(ErrorCode::SearchFailed, "x");
        let l = Loadable::Stale(7, e.clone());
        assert_eq!(l.data(), Some(&7));
        assert_eq!(l.error(), Some(&e));
        let l: Loadable<u8> = Loadable::Failed(e.clone());
        assert_eq!((l.data(), l.error()), (None, Some(&e)));
        let l: Loadable<u8> = Loadable::Empty(EmptyKind::FirstUse);
        assert_eq!((l.data(), l.error()), (None, None));
        assert_eq!(Loadable::Ready(1).error(), None);
    }

    #[test]
    fn only_errors_are_errors() {
        let kinds = [
            EmptyKind::FirstUse,
            EmptyKind::Cleared,
            EmptyKind::NoResults,
            EmptyKind::Waiting,
            EmptyKind::NotAllowed,
            EmptyKind::NotHereYet,
            EmptyKind::Error(Level::Section),
        ];
        let errors = kinds.iter().filter(|k| k.is_error()).count();
        assert_eq!(errors, 1);
    }

    #[test]
    fn each_loadable_draws_its_own_stage() {
        let now = Instant::now();
        let e = AppError::new(ErrorCode::SearchFailed, "x");
        assert_eq!(
            stage(&Loadable::<u8>::Loading { since: now }, now),
            Stage::Blank
        );
        assert_eq!(
            stage(
                &Loadable::<u8>::Loading { since: now },
                now + Duration::from_millis(250)
            ),
            Stage::Skeleton
        );
        assert_eq!(stage(&Loadable::Ready(1), now), Stage::Ready);
        assert_eq!(
            stage(&Loadable::<u8>::Empty(EmptyKind::Cleared), now),
            Stage::Empty(EmptyKind::Cleared)
        );
        assert_eq!(
            stage(&Loadable::<u8>::Failed(e.clone()), now),
            Stage::Failed
        );
        assert_eq!(stage(&Loadable::Stale(1, e), now), Stage::Stale);
    }

    #[test]
    fn state_colours_are_the_tokens_by_tone() {
        for t in [Tokens::dark(), Tokens::light()] {
            assert_eq!(tone_color(&t, Tone::Ok), t.marks.ok);
            assert_eq!(tone_color(&t, Tone::Warn), t.marks.warn);
            assert_eq!(tone_color(&t, Tone::Bad), t.marks.bad);
        }
    }

    #[test]
    fn a_rows_preview_draws_one_to_five_rows() {
        assert_eq!(Preview::Rows(0).row_count(), 1);
        assert_eq!(Preview::Rows(3).row_count(), 3);
        assert_eq!(Preview::Rows(40).row_count(), 5);
        assert_eq!(Preview::Rows(3).size(), (210.0, 108.0));
        assert_eq!(Preview::Blocks.row_count(), 0);
    }

    #[test]
    fn a_preview_sits_level_in_faint_ink() {
        assert_eq!(PREVIEW_INK, 0.45);
    }

    #[test]
    fn headline_length_is_counted_in_words() {
        assert_eq!(headline_words("Your repositories appear here"), 4);
        assert_eq!(headline_words("Nothing waits here"), 3);
    }
}
