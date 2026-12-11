use std::sync::Arc;

use rune::{El, col, el, row, text};

use super::button::Size;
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
    Control(El, f32),
}

pub struct SettingsRow {
    pub key: String,
    pub label: String,
    pub secondary: Option<String>,
    pub trailing: Trailing,
}

impl SettingsRow {
    pub fn new(key: impl Into<String>, label: impl Into<String>) -> SettingsRow {
        SettingsRow {
            key: key.into(),
            label: label.into(),
            secondary: None,
            trailing: Trailing::Nothing,
        }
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

    fn build(self, t: &Tokens, column: f32) -> El {
        let h = self.height();
        let mut words = col().gap(space::XS).grow(1.0).min_w(0.0).child(
            text(self.label.clone())
                .font(ty::ROW)
                .color(t.text)
                .truncate(),
        );
        if let Some(s) = &self.secondary {
            words = words.child(text(s.clone()).font(ty::BODY).color(t.muted).wrap());
        }
        let trailing = match self.trailing {
            Trailing::Nothing => None,
            Trailing::Value(v) => Some(
                row()
                    .w(column.max(0.0))
                    .justify_end()
                    .child(text(v).font(ty::BODY).color(t.muted)),
            ),
            Trailing::Control(c, _) => Some(row().w(column).justify_end().child(c)),
        };
        let mut r = row()
            .key(self.key)
            .w_full()
            .h(h)
            .gap(space::L)
            .center_y()
            .border_sides([0.0, 0.0, 1.0, 0.0], t.edge)
            .child(words);
        if let Some(c) = trailing {
            r = r.child(c);
        }
        r
    }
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
                _ => 0.0,
            })
            .collect::<Vec<_>>(),
    );
    let mut out = col()
        .key(key.to_owned())
        .role("group")
        .label(title.to_owned())
        .w_full()
        .child(
            row().w_full().h(space::ROW_COMPACT).center_y().child(
                text(title.to_uppercase())
                    .font(ty::TITLE)
                    .color(t.muted)
                    .a11y_hidden(),
            ),
        )
        .child(el().w_full().h(1.0).fill(t.edge).a11y_hidden());
    for r in rows {
        out = out.child(r.build(t, column));
    }
    if let Some(f) = footer {
        out = out.child(
            text(f.to_owned())
                .font(ty::BODY)
                .color(t.muted)
                .wrap()
                .w_full()
                .pt(space::S),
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
}

impl Cell {
    pub fn name(s: impl Into<String>) -> Cell {
        Cell {
            kind: CellKind::Name,
            text: s.into(),
        }
    }
    pub fn plain(s: impl Into<String>) -> Cell {
        Cell {
            kind: CellKind::Plain,
            text: s.into(),
        }
    }
    pub fn number(s: impl Into<String>) -> Cell {
        Cell {
            kind: CellKind::Number,
            text: s.into(),
        }
    }
    pub fn size(bytes: u64) -> Cell {
        Cell::number(bytes_text(bytes))
    }
    pub fn path(s: impl Into<String>) -> Cell {
        Cell {
            kind: CellKind::Path,
            text: s.into(),
        }
    }
}

pub const PATH_CHARS: usize = 28;

pub type Press = Arc<dyn Fn(&mut State) + Send + Sync>;

pub struct TableRow {
    pub key: String,
    pub cells: Vec<Cell>,
    pub on_press: Option<Press>,
    pub actions: Vec<El>,
    pub selected: bool,
}

impl TableRow {
    pub fn new(key: impl Into<String>, cells: Vec<Cell>) -> TableRow {
        TableRow {
            key: key.into(),
            cells,
            on_press: None,
            actions: Vec::new(),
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

    pub fn selected(mut self, selected: bool) -> TableRow {
        self.selected = selected;
        self
    }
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
    let mut out = col().key(key.to_owned()).w_full();
    if has_header(headers.len()) {
        let mut h = row()
            .w_full()
            .h(space::ROW_COMPACT)
            .gap(space::L)
            .px(space::S)
            .center_y()
            .border_sides([0.0, 0.0, 1.0, 0.0], t.edge);
        for (i, name) in headers.iter().enumerate() {
            let kind = if right.contains(&i) {
                CellKind::Number
            } else {
                CellKind::Plain
            };
            h = h.child(
                cell_box(i, kind).child(text(name.to_uppercase()).font(ty::TITLE).color(t.muted)),
            );
        }
        out = out.child(h);
    }
    for r in rows {
        let pressable = r.on_press.is_some();
        let mut line = row()
            .key(r.key.clone())
            .w_full()
            .h(space::ROW_COMPACT)
            .gap(space::L)
            .px(space::S)
            .center_y()
            .border_sides([0.0, 0.0, 1.0, 0.0], t.edge)
            .hover_group();
        for (i, c) in r.cells.iter().enumerate() {
            let content = match c.kind {
                CellKind::Name => text(c.text.clone()).font(ty::ROW).color(t.text).truncate(),
                CellKind::Plain => text(c.text.clone())
                    .font(ty::BODY)
                    .color(t.muted)
                    .truncate(),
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
        if pressable {
            line = line.child(icon(Icon::Chevron, t.muted, 14.0));
        }
        if r.selected {
            line = line.child(super::console::leading_bar(t));
        }
        if let Some(f) = r.on_press {
            line = super::console::focusable(line.hit(), t).on_press(move |s: &mut State| f(s));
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
