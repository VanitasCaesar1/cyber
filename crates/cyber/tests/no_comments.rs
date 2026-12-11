use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use ra_ap_rustc_lexer::{strip_shebang, tokenize, FrontmatterAllowed, TokenKind};

const BASELINE: &str = "tests/comments.baseline";
const LOWER: &str = "CYBER_COMMENTS_BASELINE";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn rust_files(root: &Path) -> Vec<String> {
    let out = Command::new("git")
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            "*.rs",
        ])
        .current_dir(root)
        .output()
        .expect("git lists the repository's Rust files");
    assert!(out.status.success(), "git ls-files failed");
    let mut files: Vec<String> = String::from_utf8(out.stdout)
        .unwrap()
        .split('\0')
        .filter(|p| !p.is_empty() && root.join(p).is_file())
        .map(str::to_owned)
        .collect();
    files.sort();
    files.dedup();
    files
}

fn comments(source: &str) -> usize {
    let start = strip_shebang(source).unwrap_or(0);
    let text = &source[start..];
    let mut at = 0usize;
    let mut count = 0;
    let mut safety = false;
    let mut one_line = false;
    for token in tokenize(text, FrontmatterAllowed::No) {
        let piece = &text[at..at + token.len as usize];
        at += token.len as usize;
        match token.kind {
            TokenKind::Whitespace => {
                one_line = piece.matches('\n').count() == 1;
            }
            TokenKind::LineComment { doc_style: None } => {
                if piece.starts_with("// SAFETY:") {
                    safety = true;
                } else if !(safety && one_line) {
                    safety = false;
                    count += 1;
                }
                one_line = false;
            }
            TokenKind::LineComment { .. } | TokenKind::BlockComment { .. } => {
                safety = false;
                one_line = false;
                count += 1;
            }
            _ => {
                safety = false;
                one_line = false;
            }
        }
    }
    count
}

fn counts(root: &Path) -> BTreeMap<String, usize> {
    rust_files(root)
        .into_iter()
        .filter_map(|path| {
            let source = fs::read_to_string(root.join(&path)).unwrap();
            let n = comments(&source);
            (n > 0).then_some((path, n))
        })
        .collect()
}

fn read_baseline(path: &Path) -> BTreeMap<String, usize> {
    fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let (n, file) = l.split_once(' ').expect("each line is `<count> <path>`");
            (file.to_owned(), n.parse().expect("a count"))
        })
        .collect()
}

fn write_baseline(path: &Path, counts: &BTreeMap<String, usize>) {
    let text: String = counts.iter().map(|(f, n)| format!("{n} {f}\n")).collect();
    fs::write(path, text).unwrap();
}

#[test]
fn no_file_gains_a_comment() {
    let root = root();
    let baseline_path = Path::new(env!("CARGO_MANIFEST_DIR")).join(BASELINE);
    let baseline = read_baseline(&baseline_path);
    let now = counts(&root);

    let risen: Vec<String> = now
        .iter()
        .filter(|(f, n)| **n > baseline.get(*f).copied().unwrap_or(0))
        .map(|(f, n)| {
            format!(
                "{f}: {n}, allowed {}",
                baseline.get(f).copied().unwrap_or(0)
            )
        })
        .collect();
    let fallen: Vec<String> = baseline
        .iter()
        .filter(|(f, n)| now.get(*f).copied().unwrap_or(0) < **n)
        .map(|(f, n)| {
            format!(
                "{f}: {} now, {n} in the baseline",
                now.get(f).copied().unwrap_or(0)
            )
        })
        .collect();

    if std::env::var_os(LOWER).is_some() && (risen.is_empty() || !baseline_path.exists()) {
        write_baseline(&baseline_path, &now);
        return;
    }

    assert!(
        risen.is_empty(),
        "Cyber's code has no comments, doc comments included (AGENTS.md). Put the fact in a name, a type, a test or the design doc. \
         Help text for a command or flag goes in #[command(about = \"…\")] or #[arg(help = \"…\")]; \
         `// SAFETY:` on an unsafe block is the one kind allowed.\n{}",
        risen.join("\n")
    );
    assert!(
        fallen.is_empty(),
        "Fewer comments than the baseline: lower it with `{LOWER}=1 cargo test -p cyber --test no_comments`.\n{}",
        fallen.join("\n")
    );
}

#[test]
fn the_lexer_counts_comments_and_not_text_that_looks_like_one() {
    let source = r##"#!/usr/bin/env rust
//! module
/// item
fn f() -> &'static str {
    let a = "// not a comment";
    let b = r#"/* nor this */"#;
    let c = '/';
    // one
    /* two /* nested */ still two */
    // SAFETY: allowed
    // and its second line
    let _ = unsafe { g() };

    // three
    a
}
"##;
    assert_eq!(comments(source), 5);
}
