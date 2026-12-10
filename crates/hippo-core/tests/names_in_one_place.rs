//! `names_in_one_place`: no detector compares with a quoted program name.
//!
//! hippo answers to two names (`docs/designs/rename.md`, Transcript
//! matching), and the list lives in `hippo_core::names`. This test reads
//! every `.rs` file under `crates/*/src` and `app/*/src`, skips test code and
//! `names.rs`, and fails on any form that compares with a name, for either
//! name. A new detector then can't forget the other one. Printed messages
//! (`format!("hippo: …")`) are not comparisons and are not flagged.

use std::fs;
use std::path::{Path, PathBuf};

use regex::Regex;

/// Source folders that hold shipped code, relative to the repository root.
/// `app/` is its own Cargo workspace; its `src` folders are read when it is
/// there.
const ROOTS: [&str; 2] = ["crates", "app"];

/// Files that *define* a name rather than detect one, with the reason. The
/// MCP server names its own tools; their second names are rename.md's
/// phase 2, and nothing in them reads a transcript.
const DEFINES: [(&str, &str); 1] = [(
    "crates/hippo/src/cmd/mcp/server.rs",
    "defines the MCP tools it serves (phase 2 renames them)",
)];

/// `"hippo_<word>"` literals that are not tool names: a record's field.
const NOT_TOOLS: [&str; 1] = ["hippo_version"];

fn forms() -> Vec<(&'static str, Regex)> {
    let name = "(?:hippo|cyber)";
    let form = |what: &'static str, re: String| (what, Regex::new(&re).expect("valid regex"));
    vec![
        form("comparison", format!(r#"[=!]=\s*"{name}""#)),
        form("Some(name)", format!(r#"Some\(\s*&?"{name}"\s*\)"#)),
        form("match arm", format!(r#""{name}"\s*(?:=>|if\b|\|)"#)),
        form(
            "string test",
            format!(r#"(?:contains|starts_with|ends_with)\(\s*&?"{name}"#),
        ),
        form("tool-name literal", format!(r#""{name}_[a-z0-9_]*""#)),
        form("regex literal", format!(r"\\b{name}|{name}\(")),
        form(
            "home variable read directly",
            r#"var(?:_os)?\(\s*"(?:HIPPO|CYBER)_HOME""#.to_owned(),
        ),
    ]
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The lines of `text` outside test modules and comments, with their numbers.
/// A test module is a `#[cfg(test)]` at the start of a line followed by
/// `mod …` (out of line, or inline up to the `}` that starts a line).
fn shipped_lines(text: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut lines = text.lines().enumerate().peekable();
    while let Some((i, line)) = lines.next() {
        if line.starts_with("#[cfg(test)]") || line.starts_with("#[cfg(all(test") {
            if let Some((_, next)) = lines.peek() {
                if next.starts_with("mod ") || next.starts_with("pub mod ") {
                    let inline = next.trim_end().ends_with('{');
                    lines.next();
                    if inline {
                        for (_, l) in lines.by_ref() {
                            if l.starts_with('}') {
                                break;
                            }
                        }
                    }
                    continue;
                }
            }
        }
        let t = line.trim_start();
        if t.starts_with("//") {
            continue;
        }
        out.push((i + 1, line));
    }
    out
}

fn is_test_file(path: &Path) -> bool {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    stem == "tests"
        || stem.ends_with("_tests")
        || path.components().any(|c| c.as_os_str() == "tests")
}

/// What the source check flags in `text`, as `line: form: text`.
fn flagged(text: &str) -> Vec<String> {
    let forms = forms();
    let mut found = Vec::new();
    for (n, line) in shipped_lines(text) {
        for (what, re) in &forms {
            let Some(m) = re.find(line) else { continue };
            if *what == "tool-name literal"
                && NOT_TOOLS
                    .iter()
                    .any(|ok| line[m.start()..].starts_with(&format!("\"{ok}\"")))
            {
                continue;
            }
            found.push(format!("{n}: {what}: {}", line.trim()));
        }
    }
    found
}

#[test]
fn names_in_one_place() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for root in ROOTS {
        let Ok(members) = fs::read_dir(repo.join(root)) else {
            continue;
        };
        for member in members.flatten() {
            rust_files(&member.path().join("src"), &mut files);
        }
    }
    assert!(
        files.len() > 50,
        "found only {} source files: is the layout what this test reads?",
        files.len()
    );
    files.sort();
    let mut problems = Vec::new();
    for file in files {
        let rel = file
            .strip_prefix(&repo)
            .unwrap_or(&file)
            .components()
            .collect::<PathBuf>()
            .to_string_lossy()
            .replace("/../", "/");
        let rel = rel.trim_start_matches("../").to_owned();
        if is_test_file(&file)
            || file.file_name().is_some_and(|n| n == "names.rs")
            || DEFINES.iter().any(|(path, _)| rel.ends_with(path))
        {
            continue;
        }
        let text = fs::read_to_string(&file).unwrap();
        for f in flagged(&text) {
            problems.push(format!("{rel}:{f}"));
        }
    }
    assert!(
        problems.is_empty(),
        "these compare with a program name or read a home variable directly; \
         ask hippo_core::names instead (docs/designs/rename.md):\n{}",
        problems.join("\n")
    );
}

#[test]
fn the_check_flags_every_form_for_either_name() {
    for name in ["hippo", "cyber"] {
        let cases = [
            format!(r#"if prog == "{name}" {{"#),
            format!(r#"if prog != "{name}" {{"#),
            format!(r#"match x.first() {{ Some("{name}") => 1, _ => 0 }}"#),
            format!(r#"match x.first() {{ Some(&"{name}") => 1, _ => 0 }}"#),
            format!(r#""{name}" => run(),"#),
            format!(r#""{name}" if ok => run(),"#),
            format!(r#"c.contains("{name} ")"#),
            format!(r#"c.starts_with("{name}")"#),
            format!(r#"c.ends_with("{name}")"#),
            format!(r#"match tool {{ "{name}_ask" => 1, _ => 0 }}"#),
            format!(r#"Regex::new(r"\b{name}\s+ask")"#),
            format!(r#"Regex::new(r"{name}(\s+ask)")"#),
            format!(r#"let h = std::env::var("{}_HOME");"#, name.to_uppercase()),
            format!(
                r#"let h = std::env::var_os("{}_HOME");"#,
                name.to_uppercase()
            ),
        ];
        for case in cases {
            assert_eq!(flagged(&case).len(), 1, "not flagged: {case}");
        }
    }
}

#[test]
fn the_check_leaves_printed_text_and_test_code_alone() {
    let text = r#"
fn say() -> String { format!("hippo: {}", 1) }
// if prog == "hippo" {
/// "hippo_ask" in a comment
let record = shared["hippo_version"];
#[cfg(test)]
mod tests {
    fn t() { assert!(prog == "hippo"); }
}
fn after() {}
"#;
    assert!(flagged(text).is_empty(), "{:?}", flagged(text));
    let after = "#[cfg(test)]\nmod tests {\n    let a = 1;\n}\nlet b = prog == \"cyber\";\n";
    assert_eq!(flagged(after).len(), 1);
}
