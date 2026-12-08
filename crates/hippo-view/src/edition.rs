//! Plain text from Markdown and the first sentences of a text, as the
//! night's views and `brief` show them. Reads nothing; writes nothing.

use crate::text::visible;

// ---------------------------------------------------------------------------
// Words

/// Markdown as plain text, on one line: emphasis, code marks, heading
/// marks, list marks and link targets taken out.
pub fn plain(text: &str) -> String {
    let mut lines = Vec::new();
    let mut fenced = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced || t.starts_with('|') || t.chars().all(|c| "-=*_ ".contains(c)) {
            continue;
        }
        let t = t.trim_start_matches('#').trim_start();
        let t = t
            .strip_prefix("- ")
            .or_else(|| t.strip_prefix("* "))
            .unwrap_or(t);
        lines.push(t.to_owned());
    }
    let mut s = lines.join(" ");
    // [text](url) → text
    while let Some(open) = s.find("](") {
        let Some(start) = s[..open].rfind('[') else {
            break;
        };
        let Some(close) = s[open..].find(')') else {
            break;
        };
        let label = s[start + 1..open].to_owned();
        s.replace_range(start..open + close + 1, &label);
    }
    let s = s.replace("**", "").replace("__", "").replace('`', "");
    let s = single_emphasis(&s);
    visible(&s.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// `*word*` and `_word_` without their marks; a `*` or `_` inside a word
/// (`2*3`, `snake_case`) or standing alone stays.
fn single_emphasis(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    for (i, &c) in chars.iter().enumerate() {
        if c == '*' || c == '_' {
            let before = i.checked_sub(1).map(|j| chars[j]);
            let after = chars.get(i + 1).copied();
            let edge = |x: Option<char>| {
                x.is_none_or(|x| x.is_whitespace() || "([{\"'“‘.,;:!?)]}”’".contains(x))
            };
            let opens = edge(before) && after.is_some_and(|a| !a.is_whitespace() && a != c);
            let closes = edge(after) && before.is_some_and(|b| !b.is_whitespace() && b != c);
            if opens || closes {
                continue;
            }
        }
        out.push(c);
    }
    out
}

/// `text`'s whole sentences up to `max` characters; when even the first
/// is longer, cut at a word with an ellipsis.
pub fn sentences(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let mut out = String::new();
    for s in text.split_inclusive(". ") {
        if out.chars().count() + s.chars().count() > max {
            break;
        }
        out.push_str(s);
    }
    let out = out.trim().to_owned();
    if !out.is_empty() {
        return out;
    }
    let mut cut = String::new();
    for w in text.split(' ') {
        if cut.chars().count() + w.chars().count() + 1 > max.saturating_sub(1) {
            break;
        }
        if !cut.is_empty() {
            cut.push(' ');
        }
        cut.push_str(w);
    }
    cut.push('…');
    cut
}

#[cfg(test)]
#[allow(clippy::disallowed_methods)] // the tests build a synthetic home
mod tests;
