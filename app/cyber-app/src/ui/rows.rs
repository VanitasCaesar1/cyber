use std::sync::Arc;

use rune::{El, Tx, col, el, row, text};

use super::button::Size;
use super::console::{SEGMENT_CORNER, SEGMENT_PAD};
use super::icons::{Icon, icon};
use super::state;
use super::ty;
use crate::State;
use crate::data::Tone;
use crate::tokens::{Tokens, space};

pub fn chip_token(t: &Tokens, name: &str, letter: char, ring: Option<Tone>) -> El {
    let square = row()
        .key(format!("mark/{name}"))
        .size(space::CONTROL_COMPACT, space::CONTROL_COMPACT)
        .radius(space::CORNER)
        .continuous_corners()
        .center()
        .a11y_hidden()
        .child(text(letter.to_string()).font(ty::ROW).color(t.text));
    match ring {
        Some(tone) => state::ring(t, tone, square),
        None => square.border(1.0, t.edge_strong),
    }
}

pub fn bytes_text(bytes: u64) -> String {
    const UNITS: [(&str, f64); 3] = [("GB", 1e9), ("MB", 1e6), ("KB", 1e3)];
    for (unit, size) in UNITS {
        if bytes as f64 >= size {
            let n = bytes as f64 / size;
            let one = format!("{n:.1}");
            return if n < 10.0 && one != "10.0" {
                format!("{one} {unit}")
            } else {
                format!("{n:.0} {unit}")
            };
        }
    }
    format!("{bytes} B")
}

pub fn middle_truncate(s: &str, max: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max {
        return s.to_owned();
    }
    if max <= 1 {
        return "\u{2026}".chars().take(max).collect();
    }
    let keep = max - 1;
    let tail = keep / 2;
    let head = keep - tail;
    let mut out: String = chars[..head].iter().collect();
    out.push('\u{2026}');
    out.extend(&chars[chars.len() - tail..]);
    out
}

pub const FILTER_AFTER: usize = 20;

pub fn needs_filter(n: usize) -> bool {
    n > FILTER_AFTER
}

pub fn button_width(shown: &str, size: Size) -> f32 {
    shown.chars().count() as f32 * 7.3 + 2.0 * size.padding() + 2.0
}

pub fn trailing_width(widths: &[f32]) -> f32 {
    widths.iter().copied().fold(0.0, f32::max)
}

pub enum Trailing {
    Nothing,
    Value(String),
    Path(String),
    Control(El, f32),
}

pub struct SettingsRow {
    pub key: String,
    pub label: String,
    pub secondary: Option<String>,
    pub one_line: bool,
    pub tip: Option<String>,
    pub below: Option<El>,
    pub trailing: Trailing,
}

impl SettingsRow {
    pub fn new(key: impl Into<String>, label: impl Into<String>) -> SettingsRow {
        SettingsRow {
            key: key.into(),
            label: label.into(),
            secondary: None,
            one_line: false,
            tip: None,
            below: None,
            trailing: Trailing::Nothing,
        }
    }

    pub fn one_line(mut self) -> SettingsRow {
        self.one_line = true;
        self
    }

    pub fn tip(mut self, tip: impl Into<String>) -> SettingsRow {
        self.tip = Some(tip.into());
        self
    }

    pub fn below(mut self, below: El) -> SettingsRow {
        self.below = Some(below);
        self
    }

    pub fn path(mut self, v: impl Into<String>) -> SettingsRow {
        self.trailing = Trailing::Path(v.into());
        self
    }

    pub fn secondary(mut self, s: impl Into<String>) -> SettingsRow {
        self.secondary = Some(s.into());
        self
    }

    pub fn value(mut self, v: impl Into<String>) -> SettingsRow {
        self.trailing = Trailing::Value(v.into());
        self
    }

    pub fn control(mut self, control: El, width: f32) -> SettingsRow {
        self.trailing = Trailing::Control(control, width);
        self
    }

    pub fn height(&self) -> f32 {
        if self.secondary.is_some() {
            space::ROW_TALL
        } else {
            space::ROW_REGULAR
        }
    }

    fn build(mut self, t: &Tokens, column: f32, last: bool) -> El {
        let h = self.height();
        let pad = if self.below.is_some() { space::S } else { 0.0 };
        let mut words = col().gap(space::XS).grow(1.0).min_w(0.0).child(
            text(self.label.clone())
                .font(ty::BODY)
                .color(t.text)
                .truncate(),
        );
        if let Some(s) = &self.secondary {
            let line = text(s.clone()).font(ty::BODY).color(t.muted);
            words = words.child(if self.one_line {
                line.truncate().help_when_truncated(s.clone())
            } else {
                line.wrap()
            });
        }
        if let Some(below) = self.below.take() {
            words = words.child(below);
        }
        let trailing = match self.trailing {
            Trailing::Nothing => None,
            Trailing::Value(v) => Some(
                row()
                    .w(column.max(0.0))
                    .justify_end()
                    .child(text(v).font(ty::BODY_NUMBER).color(t.muted).nowrap()),
            ),
            Trailing::Path(p) => Some(
                row()
                    .w(column.max(0.0))
                    .justify_end()
                    .child(path_text(t, &p)),
            ),
            Trailing::Control(c, _) => Some(row().w(column).justify_end().child(c)),
        };
        let mut r = row()
            .key(self.key)
            .w_full()
            .min_h(h)
            .py(pad)
            .gap(space::L)
            .center_y()
            .border_sides([0.0, 0.0, if last { 0.0 } else { 1.0 }, 0.0], t.edge)
            .child(words);
        if let Some(tip) = self.tip {
            r = r.help(tip);
        }
        if let Some(c) = trailing {
            r = r.child(c);
        }
        r
    }
}

pub fn value_width(shown: &str) -> f32 {
    shown.chars().count() as f32 * 7.4
}

pub fn path_text(t: &Tokens, path: &str) -> El {
    text(middle_truncate(path, PATH_CHARS))
        .font(ty::MONO)
        .color(t.muted)
        .help(path.to_owned())
}

pub fn box_fill(t: &Tokens) -> rune::Color {
    if t.dark { t.frame } else { t.well }
}

pub fn group(
    t: &Tokens,
    key: &str,
    title: &str,
    rows: Vec<SettingsRow>,
    footer: Option<&str>,
) -> El {
    let column = trailing_width(
        &rows
            .iter()
            .map(|r| match &r.trailing {
                Trailing::Control(_, w) => *w,
                Trailing::Value(v) => value_width(v),
                Trailing::Path(p) => value_width(&middle_truncate(p, PATH_CHARS)),
                Trailing::Nothing => 0.0,
            })
            .collect::<Vec<_>>(),
    );
    let mut out = col()
        .key(key.to_owned())
        .role("group")
        .label(title.to_owned())
        .w_full()
        .gap(space::S)
        .child(
            text(title.to_owned())
                .font(ty::HEADING)
                .color(t.text)
                .role("heading")
                .level(3)
                .label(title.to_owned()),
        );
    if !rows.is_empty() {
        let last = rows.len() - 1;
        let mut boxed = col()
            .w_full()
            .px(space::M)
            .radius(space::CORNER_PANEL)
            .continuous_corners()
            .fill(box_fill(t))
            .border(space::HAIRLINE, t.edge);
        for (i, r) in rows.into_iter().enumerate() {
            boxed = boxed.child(r.build(t, column, i == last));
        }
        out = out.child(boxed);
    }
    if let Some(f) = footer {
        out = out.child(
            text(f.to_owned())
                .font(ty::BODY)
                .color(t.muted)
                .wrap()
                .w_full(),
        );
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellKind {
    Name,
    Plain,
    Number,
    Path,
    Chip,
}

impl CellKind {
    pub fn right_aligned(self) -> bool {
        self == CellKind::Number
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cell {
    pub kind: CellKind,
    pub text: String,
    pub mark: Option<Tone>,
    pub letter: Option<char>,
}

impl Cell {
    fn of(kind: CellKind, text: String) -> Cell {
        Cell {
            kind,
            text,
            mark: None,
            letter: None,
        }
    }
    pub fn name(s: impl Into<String>) -> Cell {
        Cell::of(CellKind::Name, s.into())
    }
    pub fn plain(s: impl Into<String>) -> Cell {
        Cell::of(CellKind::Plain, s.into())
    }
    pub fn marked(s: impl Into<String>, mark: Option<Tone>) -> Cell {
        Cell {
            mark,
            ..Cell::plain(s)
        }
    }
    pub fn chip(name: impl Into<String>, letter: char, ring: Option<Tone>) -> Cell {
        Cell {
            mark: ring,
            letter: Some(letter),
            ..Cell::of(CellKind::Chip, name.into())
        }
    }
    pub fn number(s: impl Into<String>) -> Cell {
        Cell::of(CellKind::Number, s.into())
    }
    pub fn size(bytes: u64) -> Cell {
        Cell::number(bytes_text(bytes))
    }
    pub fn path(s: impl Into<String>) -> Cell {
        Cell::of(CellKind::Path, s.into())
    }
}

pub const PATH_CHARS: usize = 28;

pub type Press = Arc<dyn Fn(&mut State) + Send + Sync>;

pub struct TableRow {
    pub key: String,
    pub cells: Vec<Cell>,
    pub on_press: Option<Press>,
    pub actions: Vec<El>,
    pub trailing: Option<(El, f32)>,
    pub external: bool,
    pub selected: bool,
}

impl TableRow {
    pub fn new(key: impl Into<String>, cells: Vec<Cell>) -> TableRow {
        TableRow {
            key: key.into(),
            cells,
            on_press: None,
            actions: Vec::new(),
            trailing: None,
            external: false,
            selected: false,
        }
    }

    pub fn on_press(mut self, f: impl Fn(&mut State) + Send + Sync + 'static) -> TableRow {
        self.on_press = Some(Arc::new(f));
        self
    }

    pub fn actions(mut self, actions: Vec<El>) -> TableRow {
        self.actions = actions;
        self
    }

    pub fn external(mut self) -> TableRow {
        self.external = true;
        self
    }

    pub fn trailing(mut self, control: El, width: f32) -> TableRow {
        self.trailing = Some((control, width));
        self
    }

    pub fn selected(mut self, selected: bool) -> TableRow {
        self.selected = selected;
        self
    }
}

pub fn segmented_width(labels: &[&str]) -> f32 {
    labels
        .iter()
        .map(|l| l.chars().count() as f32 * 7.3 + 2.0 * space::M + SEGMENT_PAD)
        .sum::<f32>()
        + SEGMENT_PAD
        + 2.0 * space::HAIRLINE
}

pub fn segmented<S: 'static>(
    t: &Tokens,
    key: &str,
    label: &str,
    options: &[(&str, bool)],
    pick: impl Fn(&mut S, &mut Tx, usize) + Clone + 'static,
) -> El {
    let mut out = row()
        .key(key.to_owned())
        .role("radio-group")
        .label(label.to_owned())
        .focus_group()
        .radius(space::CORNER)
        .continuous_corners()
        .border(space::HAIRLINE, t.edge_strong)
        .padding(SEGMENT_PAD)
        .gap(SEGMENT_PAD)
        .center_y();
    for (i, (name, selected)) in options.iter().enumerate() {
        let pick = pick.clone();
        let mut one = row()
            .key(format!("{key}/{}", name.to_lowercase()))
            .role("radio-button")
            .label((*name).to_owned())
            .a11y_selected(*selected)
            .focusable(true)
            .hit()
            .h(space::CONTROL_COMPACT - 2.0 * SEGMENT_PAD)
            .px(space::M)
            .radius(SEGMENT_CORNER)
            .continuous_corners()
            .center()
            .press_fill(t.edge)
            .child(
                text((*name).to_owned())
                    .font(ty::TITLE)
                    .color(if *selected { t.text } else { t.muted })
                    .a11y_hidden(),
            )
            .on_press(move |s: &mut S, tx: &mut Tx| pick(s, tx, i));
        one = if *selected {
            one.fill(t.edge)
        } else {
            one.hover_fill(t.raised)
        };
        out = out.child(super::console::quick(super::console::focusable(one, t)));
    }
    out
}

pub fn has_header(columns: usize) -> bool {
    columns >= 3
}

pub fn table(
    t: &Tokens,
    key: &str,
    headers: &[&str],
    widths: &[f32],
    right: &[usize],
    rows: Vec<TableRow>,
) -> El {
    let cell_box = |i: usize, kind: CellKind| {
        let w = widths.get(i).copied().unwrap_or(0.0);
        let b = row().min_w(0.0).center_y();
        let b = if w > 0.0 { b.w(w) } else { b.grow(1.0) };
        if kind.right_aligned() {
            b.justify_end()
        } else {
            b
        }
    };
    let mut out = col()
        .key(key.to_owned())
        .w_full()
        .radius(space::CORNER_PANEL)
        .continuous_corners()
        .clip_rounded(space::CORNER_PANEL)
        .fill(box_fill(t))
        .border(space::HAIRLINE, t.edge);
    let any_press = rows.iter().any(|r| r.on_press.is_some());
    let trailing_w = trailing_width(
        &rows
            .iter()
            .filter_map(|r| r.trailing.as_ref().map(|(_, w)| *w))
            .collect::<Vec<_>>(),
    );
    let last = rows.len().saturating_sub(1);
    if has_header(headers.len()) {
        let mut h = row()
            .w_full()
            .h(space::ROW_COMPACT)
            .gap(space::L)
            .px(space::M)
            .center_y()
            .border_sides([0.0, 0.0, 1.0, 0.0], t.edge);
        for (i, name) in headers.iter().enumerate() {
            let kind = if right.contains(&i) {
                CellKind::Number
            } else {
                CellKind::Plain
            };
            h = h.child(
                cell_box(i, kind).child(text((*name).to_owned()).font(ty::CAPTION).color(t.muted)),
            );
        }
        if trailing_w > 0.0 {
            h = h.child(el().w(trailing_w).a11y_hidden());
        }
        if any_press {
            h = h.child(el().w(space::CHEVRON).a11y_hidden());
        }
        out = out.child(h);
    }
    for (n, r) in rows.into_iter().enumerate() {
        let pressable = r.on_press.is_some();
        let words = r
            .cells
            .iter()
            .map(|c| c.text.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let mut line = row()
            .key(r.key.clone())
            .w_full()
            .h(space::ROW_COMPACT)
            .gap(space::L)
            .px(space::M)
            .center_y()
            .border_sides([0.0, 0.0, if n == last { 0.0 } else { 1.0 }, 0.0], t.edge)
            .hover_group();
        for (i, c) in r.cells.iter().enumerate() {
            let content = match c.kind {
                CellKind::Name => text(c.text.clone())
                    .font(ty::ROW)
                    .color(t.text)
                    .truncate()
                    .help(c.text.clone()),
                CellKind::Plain => {
                    let words = text(c.text.clone())
                        .font(ty::BODY)
                        .color(t.muted)
                        .truncate()
                        .help(c.text.clone());
                    match c.mark {
                        Some(tone) => row()
                            .gap(space::S)
                            .center_y()
                            .min_w(0.0)
                            .child(state::dot(t, tone))
                            .child(words),
                        None => words,
                    }
                }
                CellKind::Chip => row()
                    .gap(space::M)
                    .center_y()
                    .min_w(0.0)
                    .child(chip_token(t, &c.text, c.letter.unwrap_or('?'), c.mark))
                    .child(
                        text(c.text.clone())
                            .font(ty::ROW)
                            .color(t.text)
                            .truncate()
                            .help(c.text.clone()),
                    ),
                CellKind::Number => text(c.text.clone()).font(ty::NUMBER).color(t.muted),
                CellKind::Path => text(middle_truncate(&c.text, PATH_CHARS))
                    .font(ty::MONO)
                    .color(t.muted)
                    .help(c.text.clone()),
            };
            line = line.child(cell_box(i, c.kind).child(content));
        }
        if !r.actions.is_empty() {
            let mut acts = row().gap(space::S).center_y();
            for a in r.actions {
                acts = acts.child(a);
            }
            line = line.child(acts.group_opacity(0.0, 1.0));
        }
        if trailing_w > 0.0 {
            let slot = row().w(trailing_w).justify_end().center_y();
            line = line.child(match r.trailing {
                Some((c, _)) => slot.child(c),
                None => slot,
            });
        }
        if pressable {
            let glyph = if r.external {
                Icon::Open
            } else {
                Icon::Chevron
            };
            line = line.child(icon(glyph, t.muted, space::CHEVRON));
        } else if any_press {
            line = line.child(el().w(space::CHEVRON).a11y_hidden());
        }
        if r.selected {
            line = line.child(super::console::leading_bar(t));
        }
        if let Some(f) = r.on_press {
            line = super::console::quick(
                line.hit()
                    .hover_fill(t.raised)
                    .press_fill(t.edge)
                    .focusable(true)
                    .focus_ring(space::FOCUS_WEIGHT, -2.0 * space::FOCUS_WEIGHT, t.text),
            )
            .role("button")
            .label(words)
            .on_press(move |s: &mut State| f(s));
        }
        out = out.child(line);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_human_not_raw_bytes() {
        assert_eq!(bytes_text(23_433), "23 KB");
        assert_eq!(bytes_text(1_400_000), "1.4 MB");
        assert_eq!(bytes_text(9_960), "10 KB");
        assert_eq!(bytes_text(12), "12 B");
        assert_eq!(bytes_text(340_000_000), "340 MB");
        assert_eq!(bytes_text(1_234_000_000), "1.2 GB");
        assert_eq!(Cell::size(23_433).text, "23 KB");
        assert!(Cell::size(5).kind.right_aligned());
    }

    #[test]
    fn a_long_path_is_cut_in_the_middle_and_keeps_both_ends() {
        let p = "/Users/me/Code/project/docs/designs/app-system.md";
        let cut = middle_truncate(p, 20);
        assert_eq!(cut.chars().count(), 20);
        assert!(
            cut.starts_with("/Users/m") && cut.ends_with("system.md"),
            "{cut}"
        );
        assert!(cut.contains('\u{2026}'));
        assert_eq!(middle_truncate("short.md", 20), "short.md");
        assert_eq!(middle_truncate("exactly-ten", 11), "exactly-ten");
    }

    #[test]
    fn truncation_is_safe_at_the_edges() {
        assert_eq!(middle_truncate("abcdef", 1), "\u{2026}");
        assert_eq!(middle_truncate("abcdef", 0), "");
        assert_eq!(middle_truncate("abcdef", 2).chars().count(), 2);
        assert_eq!(middle_truncate("héllo wörld ünïcode", 9).chars().count(), 9);
    }

    #[test]
    fn controls_of_one_kind_share_the_widest_width() {
        let a = button_width("KEEP", Size::Compact);
        let b = button_width("WRITE RULE", Size::Compact);
        assert!(b > a);
        assert_eq!(trailing_width(&[a, b, a]), b);
        assert_eq!(trailing_width(&[]), 0.0);
    }

    #[test]
    fn a_row_is_44_tall_and_60_with_a_second_line() {
        let r = SettingsRow::new("a", "Appearance");
        assert_eq!(r.height(), 44.0);
        assert_eq!(r.secondary("Follows the system.").height(), 60.0);
    }

    #[test]
    fn a_table_has_a_header_from_three_columns() {
        assert!(!has_header(2));
        assert!(has_header(3));
    }

    #[test]
    fn a_list_over_twenty_rows_needs_a_filter() {
        assert!(!needs_filter(20));
        assert!(needs_filter(21));
    }

    #[test]
    fn only_numbers_align_right() {
        for k in [CellKind::Name, CellKind::Plain, CellKind::Path] {
            assert!(!k.right_aligned());
        }
        assert!(CellKind::Number.right_aligned());
    }
}
