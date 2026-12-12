use std::sync::LazyLock;

use regex::Regex;

static COMMAND_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"!`[^`]+`").expect("the command-line pattern is valid"));

pub fn is_markdown(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".md") || lower.ends_with(".markdown")
}

fn fence_open(line: &str) -> Option<(char, usize, &str)> {
    let mark = line.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let run = line.chars().take_while(|c| *c == mark).count();
    if run < 3 {
        return None;
    }
    let info = line[run..].trim();
    if mark == '`' && info.contains('`') {
        return None;
    }
    Some((mark, run, info))
}

fn closes(line: &str, mark: char, run: usize) -> bool {
    let count = line.chars().take_while(|c| *c == mark).count();
    count >= run && line[count..].trim().is_empty()
}

pub fn markdown_errors(path: &str, text: &str) -> Vec<String> {
    let mut errors = Vec::new();
    let mut fence: Option<(char, usize)> = None;
    for (index, line) in text.lines().enumerate() {
        let number = index + 1;
        if line.contains("<!--") {
            errors.push(format!("{path}:{number}: an HTML comment"));
        }
        let trimmed = line.trim_start_matches(' ');
        let indent = line.len() - trimmed.len();
        if indent <= 3 {
            if let Some((mark, run)) = fence {
                if closes(trimmed, mark, run) {
                    fence = None;
                }
                continue;
            }
            if let Some((mark, run, info)) = fence_open(trimmed) {
                if info.starts_with('!') {
                    errors.push(format!(
                        "{path}:{number}: a fenced block that runs a command when the skill loads"
                    ));
                }
                fence = Some((mark, run));
                continue;
            }
        } else if fence.is_some() {
            continue;
        }
        if fence.is_none() && COMMAND_LINE.is_match(line) {
            errors.push(format!(
                "{path}:{number}: a !`…` line outside a fenced code block"
            ));
        }
    }
    errors
}
