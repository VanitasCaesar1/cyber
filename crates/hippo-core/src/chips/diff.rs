//! A unified diff of two texts, for the question `hippo chip write` and
//! `hippo chip undo` ask: the whole change, shown in full. At most 9 000
//! bytes on the new side and 64 KiB on the old one, so a plain longest-
//! common-subsequence over the lines between the unchanged ends is enough.
//! Nothing here escapes: the caller writes what it prints through
//! `packs::escape_block`.

/// The lines of `text`, each with its line feed (the last may have none).
fn lines(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tag {
    Same,
    Del,
    Add,
}

/// A diff: the unified text, and how many lines each side lost or gained.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diff {
    /// `--- `, `+++ ` and the hunks; empty when the texts are equal.
    pub text: String,
    pub removed: usize,
    pub added: usize,
}

impl Diff {
    /// Lines changed: the larger of the lines taken out and put in, so one
    /// line replaced by one is "1 line changed".
    pub fn changed(&self) -> usize {
        self.removed.max(self.added)
    }
}

/// The most cells the longest-common-subsequence table may have. Past it
/// the changed middle is shown as all removed, then all added: still the
/// whole change, only not minimal.
const MAX_CELLS: usize = 4_000_000;

/// Lines of context around a change.
const CONTEXT: usize = 3;

/// A unified diff from `old` (headed `--- old_label`) to `new` (headed
/// `+++ new_label`). `old` is `None` for a chip that doesn't exist yet: the
/// diff is against nothing.
pub fn unified(old_label: &str, new_label: &str, old: Option<&str>, new: &str) -> Diff {
    let a = lines(old.unwrap_or(""));
    let b = lines(new);
    let ops = script(&a, &b);
    let removed = ops.iter().filter(|(t, _)| *t == Tag::Del).count();
    let added = ops.iter().filter(|(t, _)| *t == Tag::Add).count();
    if removed == 0 && added == 0 {
        return Diff {
            text: String::new(),
            removed,
            added,
        };
    }
    let mut text = format!("--- {old_label}\n+++ {new_label}\n");
    // Positions in each side before op `i`.
    let mut at = Vec::with_capacity(ops.len() + 1);
    let (mut i, mut j) = (0usize, 0usize);
    for (t, _) in &ops {
        at.push((i, j));
        match t {
            Tag::Same => {
                i += 1;
                j += 1;
            }
            Tag::Del => i += 1,
            Tag::Add => j += 1,
        }
    }
    at.push((i, j));
    let changes: Vec<usize> = ops
        .iter()
        .enumerate()
        .filter(|(_, (t, _))| *t != Tag::Same)
        .map(|(k, _)| k)
        .collect();
    let mut idx = 0;
    while idx < changes.len() {
        let mut end = idx;
        while end + 1 < changes.len() && changes[end + 1] - changes[end] <= 2 * CONTEXT + 1 {
            end += 1;
        }
        let from = changes[idx].saturating_sub(CONTEXT);
        let to = (changes[end] + CONTEXT + 1).min(ops.len());
        let slice = &ops[from..to];
        let old_n = slice.iter().filter(|(t, _)| *t != Tag::Add).count();
        let new_n = slice.iter().filter(|(t, _)| *t != Tag::Del).count();
        let (oi, nj) = at[from];
        // A side with no lines names the line before the hunk, as diff does.
        let old_start = if old_n == 0 { oi } else { oi + 1 };
        let new_start = if new_n == 0 { nj } else { nj + 1 };
        text.push_str(&format!(
            "@@ -{old_start},{old_n} +{new_start},{new_n} @@\n"
        ));
        for (t, line) in slice {
            text.push(match t {
                Tag::Same => ' ',
                Tag::Del => '-',
                Tag::Add => '+',
            });
            text.push_str(line);
            if !line.ends_with('\n') {
                text.push_str("\n\\ No newline at end of file\n");
            }
        }
        idx = end + 1;
    }
    Diff {
        text,
        removed,
        added,
    }
}

/// The edit script from `a` to `b`.
fn script<'a>(a: &[&'a str], b: &[&'a str]) -> Vec<(Tag, &'a str)> {
    let mut head = 0;
    while head < a.len() && head < b.len() && a[head] == b[head] {
        head += 1;
    }
    let mut tail = 0;
    while tail < a.len() - head
        && tail < b.len() - head
        && a[a.len() - 1 - tail] == b[b.len() - 1 - tail]
    {
        tail += 1;
    }
    let (ma, mb) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
    let mut out: Vec<(Tag, &str)> = a[..head].iter().map(|l| (Tag::Same, *l)).collect();
    out.extend(middle(ma, mb));
    out.extend(a[a.len() - tail..].iter().map(|l| (Tag::Same, *l)));
    out
}

fn middle<'a>(a: &[&'a str], b: &[&'a str]) -> Vec<(Tag, &'a str)> {
    if a.is_empty() || b.is_empty() || (a.len() + 1) * (b.len() + 1) > MAX_CELLS {
        let mut out: Vec<(Tag, &str)> = a.iter().map(|l| (Tag::Del, *l)).collect();
        out.extend(b.iter().map(|l| (Tag::Add, *l)));
        return out;
    }
    let w = b.len() + 1;
    // lcs[i * w + j]: the longest common subsequence of a[i..] and b[j..].
    let mut lcs = vec![0u32; (a.len() + 1) * w];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            lcs[i * w + j] = if a[i] == b[j] {
                lcs[(i + 1) * w + j + 1] + 1
            } else {
                lcs[(i + 1) * w + j].max(lcs[i * w + j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut out = Vec::new();
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            out.push((Tag::Same, a[i]));
            i += 1;
            j += 1;
        } else if lcs[(i + 1) * w + j] >= lcs[i * w + j + 1] {
            out.push((Tag::Del, a[i]));
            i += 1;
        } else {
            out.push((Tag::Add, b[j]));
            j += 1;
        }
    }
    out.extend(a[i..].iter().map(|l| (Tag::Del, *l)));
    out.extend(b[j..].iter().map(|l| (Tag::Add, *l)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn diff(old: Option<&str>, new: &str) -> Diff {
        unified("a", "b", old, new)
    }

    #[test]
    fn equal_texts_have_no_diff() {
        let d = diff(Some("a\nb\n"), "a\nb\n");
        assert_eq!(d.text, "");
        assert_eq!(d.changed(), 0);
    }

    #[test]
    fn a_new_chip_is_a_diff_against_nothing() {
        let d = diff(None, "one\ntwo\n");
        assert_eq!(d.text, "--- a\n+++ b\n@@ -0,0 +1,2 @@\n+one\n+two\n");
        assert_eq!((d.removed, d.added), (0, 2));
    }

    #[test]
    fn one_line_replaced_is_one_line_changed_with_context() {
        let old = "1\n2\n3\n4\n5\n6\n7\n8\n9\n";
        let new = "1\n2\n3\n4\nFIVE\n6\n7\n8\n9\n";
        let d = diff(Some(old), new);
        assert_eq!(
            d.text,
            "--- a\n+++ b\n@@ -2,7 +2,7 @@\n 2\n 3\n 4\n-5\n+FIVE\n 6\n 7\n 8\n"
        );
        assert_eq!(d.changed(), 1);
    }

    #[test]
    fn far_apart_changes_are_separate_hunks_and_near_ones_merge() {
        let edit = |changed: &[usize]| -> String {
            (1..=30)
                .map(|i| {
                    if changed.contains(&i) {
                        format!("changed {i}\n")
                    } else {
                        format!("{i}\n")
                    }
                })
                .collect()
        };
        let old = edit(&[]);
        let hunks = |new: &str| diff(Some(&old), new).text.matches("@@ -").count();
        assert_eq!(hunks(&edit(&[3, 28])), 2);
        assert_eq!(hunks(&edit(&[3, 9])), 1);
        assert_eq!(hunks(&edit(&[3, 11])), 2);
    }

    #[test]
    fn deleting_everything_and_a_missing_final_line_feed() {
        let d = diff(Some("a\nb\n"), "");
        assert_eq!(d.text, "--- a\n+++ b\n@@ -1,2 +0,0 @@\n-a\n-b\n");
        let d = diff(Some("a\nb"), "a\nb\n");
        assert_eq!(
            d.text,
            "--- a\n+++ b\n@@ -1,2 +1,2 @@\n a\n-b\n\\ No newline at end of file\n+b\n"
        );
    }

    #[test]
    fn applying_the_diff_reproduces_the_new_text_on_random_edits() {
        // A small deterministic generator, no dependency.
        let mut x: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut next = move |n: u64| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x % n
        };
        for _ in 0..200 {
            let old: Vec<String> = (0..next(20)).map(|_| format!("l{}\n", next(6))).collect();
            let new: Vec<String> = (0..next(20)).map(|_| format!("l{}\n", next(6))).collect();
            let (old, new) = (old.concat(), new.concat());
            let ops = script(&lines(&old), &lines(&new));
            let from: String = ops
                .iter()
                .filter(|(t, _)| *t != Tag::Add)
                .map(|(_, l)| *l)
                .collect();
            let to: String = ops
                .iter()
                .filter(|(t, _)| *t != Tag::Del)
                .map(|(_, l)| *l)
                .collect();
            assert_eq!((from, to), (old.clone(), new.clone()));
            assert_eq!(
                unified("a", "b", Some(&old), &new).text.is_empty(),
                old == new
            );
        }
    }

    #[test]
    fn a_huge_change_falls_back_to_remove_all_then_add_all() {
        let old: String = (0..3_000).map(|i| format!("o{i}\n")).collect();
        let new: String = (0..3_000).map(|i| format!("n{i}\n")).collect();
        let d = diff(Some(&old), &new);
        assert_eq!((d.removed, d.added), (3_000, 3_000));
    }
}
