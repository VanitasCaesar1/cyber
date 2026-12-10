#![allow(clippy::disallowed_methods)]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

const RULES: [&str; 4] = [
    "banned-copy",
    "state-colour-on-text",
    "colour-literal",
    "spacing-literal",
];

const DRAWINGS: [&str; 4] = [
    "src/ui/map.rs",
    "src/ui/dotmatrix.rs",
    "src/ui/coverage.rs",
    "src/ui/chip_mark.rs",
];

const BANNED: [&str; 6] = [
    "nothing yet",
    "nothing here",
    "no data",
    "no results found",
    "empty",
    "copy command",
];

#[derive(Debug, PartialEq, Eq)]
struct Hit {
    rule: &'static str,
    line: usize,
}

fn code_of(source: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for (i, line) in source.lines().enumerate() {
        if line.trim() == "#[cfg(test)]" {
            break;
        }
        if line.trim_start().starts_with("//") {
            continue;
        }
        out.push((i + 1, line.to_owned()));
    }
    out
}

fn literals(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur: Option<String> = None;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (&mut cur, c) {
            (Some(s), '\\') => {
                s.push(c);
                if let Some(n) = chars.next() {
                    s.push(n);
                }
            }
            (Some(_), '"') => out.extend(cur.take()),
            (Some(s), c) => s.push(c),
            (None, '"') => cur = Some(String::new()),
            (None, _) => {}
        }
    }
    out
}

fn banned(lit: &str) -> bool {
    let l = lit.trim().to_lowercase();
    BANNED.contains(&l.as_str()) || l.starts_with("oops") || l.starts_with("looks like")
}

fn args_after<'a>(line: &'a str, needle: &str) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(at) = line[from..].find(needle) {
        let start = from + at + needle.len();
        let rest = &line[start..];
        let end = rest.find(')').unwrap_or(rest.len());
        out.push(&rest[..end]);
        from = start;
    }
    out
}

fn state_colour(arg: &str) -> bool {
    let a = arg.trim();
    let Some((head, field)) = a.rsplit_once('.') else {
        return false;
    };
    ["bad", "warn", "ok"].contains(&field)
        && !head.is_empty()
        && head.chars().all(|c| c.is_alphanumeric() || c == '_')
}

fn number_literal(arg: &str) -> bool {
    let a = arg.trim();
    a.starts_with(|c: char| c.is_ascii_digit())
        && a.chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == '_')
        && a.parse::<f64>() != Ok(0.0)
}

fn scan(path: &str, source: &str) -> Vec<Hit> {
    let mut hits = Vec::new();
    let colours_ok = path == "src/tokens.rs" || path == "src/ui/icons.rs";
    let spacing_ok = path == "src/tokens.rs" || DRAWINGS.contains(&path);
    for (line, text) in code_of(source) {
        let mut hit = |rule| hits.push(Hit { rule, line });
        if literals(&text).iter().any(|l| banned(l)) {
            hit("banned-copy");
        }
        if args_after(&text, ".color(").into_iter().any(state_colour) {
            hit("state-colour-on-text");
        }
        if !colours_ok && (text.contains("Color::rgb") || text.contains("Color::hex")) {
            hit("colour-literal");
        }
        if !spacing_ok {
            for call in [".gap(", ".padding(", ".px(", ".py("] {
                for arg in args_after(&text, call) {
                    if number_literal(arg) {
                        hit("spacing-literal");
                    }
                }
            }
        }
    }
    hits
}

type Counts = BTreeMap<(String, String), usize>;

fn count(hits: &[(String, Hit)]) -> Counts {
    let mut c = Counts::new();
    for (file, h) in hits {
        *c.entry((file.clone(), h.rule.to_owned())).or_default() += 1;
    }
    c
}

fn parse_debt(text: &str) -> Result<Counts, String> {
    let mut out = Counts::new();
    let mut file: Option<String> = None;
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix("[\"").and_then(|l| l.strip_suffix("\"]")) {
            file = Some(name.to_owned());
        } else if let (Some(f), Some((rule, n))) = (&file, line.split_once('=')) {
            let rule = rule.trim();
            if !RULES.contains(&rule) {
                return Err(format!("line {}: unknown rule {rule}", i + 1));
            }
            let n: usize = n
                .trim()
                .parse()
                .map_err(|_| format!("line {}: not a count", i + 1))?;
            out.insert((f.clone(), rule.to_owned()), n);
        } else {
            return Err(format!("line {}: not understood: {line}", i + 1));
        }
    }
    Ok(out)
}

fn render_debt(c: &Counts) -> String {
    let mut out = String::from(
        "# Known violations of the interface rules (tests/ui_rules.rs), counted per file and rule.\n\
         # More than listed fails. Fewer than listed also fails, until the entry is lowered:\n\
         # `UI_DEBT_UPDATE=1 cargo test --test ui_rules` lowers entries and never raises or adds one.\n\
         # The goal is an empty file before 1.0 is published.\n",
    );
    let mut last = "";
    for ((file, rule), n) in c.iter().filter(|(_, n)| **n > 0) {
        if file != last {
            let _ = write!(out, "\n[\"{file}\"]\n");
            last = file;
        }
        let _ = writeln!(out, "{rule} = {n}");
    }
    out
}

fn compare(actual: &Counts, debt: &Counts) -> (Vec<String>, Counts) {
    let mut problems = Vec::new();
    let mut lowered = debt.clone();
    let keys: std::collections::BTreeSet<_> = actual.keys().chain(debt.keys()).cloned().collect();
    for key in keys {
        let (a, d) = (
            actual.get(&key).copied().unwrap_or(0),
            debt.get(&key).copied().unwrap_or(0),
        );
        let (file, rule) = &key;
        if a > d {
            problems.push(format!("{file}: {rule} has {a}, the debt allows {d}"));
        } else if a < d {
            problems.push(format!(
                "{file}: {rule} has {a}, the debt lists {d}: lower it (UI_DEBT_UPDATE=1)"
            ));
            lowered.insert(key, a);
        }
    }
    (problems, lowered)
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            sources(&p, out);
        } else if p.extension().is_some_and(|e| e == "rs") {
            out.push(p);
        }
    }
}

#[test]
fn the_interface_rules_hold_up_to_the_debt() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    sources(&root.join("src"), &mut files);
    let mut hits = Vec::new();
    for f in files {
        let rel = f.strip_prefix(root).unwrap().to_string_lossy().into_owned();
        let source = std::fs::read_to_string(&f).unwrap();
        hits.extend(scan(&rel, &source).into_iter().map(|h| (rel.clone(), h)));
    }
    let actual = count(&hits);
    let debt_path = root.join("ui-debt.toml");
    let debt = parse_debt(&std::fs::read_to_string(&debt_path).unwrap_or_default()).unwrap();
    let (problems, lowered) = compare(&actual, &debt);

    if std::env::var_os("UI_DEBT_UPDATE").is_some() {
        std::fs::write(&debt_path, render_debt(&lowered)).unwrap();
        let raised: Vec<_> = problems.iter().filter(|p| p.contains("allows")).collect();
        assert!(
            raised.is_empty(),
            "UI_DEBT_UPDATE never raises:\n{}",
            raised
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join("\n")
        );
        return;
    }
    assert!(problems.is_empty(), "\n{}\n", problems.join("\n"));
}

fn rules_in(path: &str, source: &str) -> Vec<(&'static str, usize)> {
    scan(path, source)
        .into_iter()
        .map(|h| (h.rule, h.line))
        .collect()
}

#[test]
fn banned_copy_is_a_literal_that_is_only_the_phrase() {
    let src = "let a = \"Nothing yet\";\nlet b = \"Oops, that broke\";\nlet c = \"Looks like nothing\";\nlet d = \"No data for this week\";\nlet e = button(t, k, \"Copy command\", false);\nlet f = \"Empty\";\nlet g = \"Nothing yet to keep\";\n";
    assert_eq!(
        rules_in("src/x.rs", src),
        [
            ("banned-copy", 1),
            ("banned-copy", 2),
            ("banned-copy", 3),
            ("banned-copy", 5),
            ("banned-copy", 6),
        ]
    );
}

#[test]
fn state_colour_on_text_is_color_of_bad_warn_or_ok() {
    let src = "text(a).color(t.bad);\ntext(a).color(tokens.warn);\ntext(a).color(t.ok);\ntext(a).color(t.text);\nel().fill(t.bad);\ntext(a).color(t.muted).border(1.0, t.bad);\n";
    assert_eq!(
        rules_in("src/x.rs", src),
        [
            ("state-colour-on-text", 1),
            ("state-colour-on-text", 2),
            ("state-colour-on-text", 3),
        ]
    );
}

#[test]
fn colour_literals_are_allowed_only_in_tokens_and_icons() {
    let src = "let c = Color::rgb(1, 2, 3);\nlet d = Color::hex(\"#fff\");\nlet e = Color::TRANSPARENT;\n";
    assert_eq!(
        rules_in("src/home.rs", src),
        [("colour-literal", 1), ("colour-literal", 2)]
    );
    assert!(rules_in("src/tokens.rs", src).is_empty());
    assert!(rules_in("src/ui/icons.rs", src).is_empty());
}

#[test]
fn spacing_literals_are_numbers_in_gap_padding_px_and_py() {
    let src = "col().gap(8.0).px(space::M).py(14.0).padding(0.0).padding(space::L);\nrow().gap(GAP);\nrow().px( 20 );\n";
    assert_eq!(
        rules_in("src/home.rs", src),
        [
            ("spacing-literal", 1),
            ("spacing-literal", 1),
            ("spacing-literal", 3)
        ]
    );
    assert!(rules_in("src/ui/map.rs", src).is_empty());
}

#[test]
fn comments_and_test_modules_are_not_read() {
    let src = "// text(a).color(t.bad) and gap(8.0)\nlet x = 1;\n#[cfg(test)]\nmod tests {\n    fn f() { let c = \"Empty\"; }\n}\n";
    assert!(rules_in("src/x.rs", src).is_empty());
}

#[test]
fn the_debt_fails_on_more_and_on_fewer_and_never_raises() {
    let key = |f: &str, r: &str| (f.to_owned(), r.to_owned());
    let debt: Counts = [
        (key("a.rs", "spacing-literal"), 3),
        (key("b.rs", "banned-copy"), 1),
    ]
    .into_iter()
    .collect();
    let (p, _) = compare(&debt, &debt);
    assert!(p.is_empty());
    let more: Counts = [
        (key("a.rs", "spacing-literal"), 4),
        (key("b.rs", "banned-copy"), 1),
        (key("c.rs", "colour-literal"), 1),
    ]
    .into_iter()
    .collect();
    let (p, lowered) = compare(&more, &debt);
    assert_eq!(p.len(), 2, "{p:?}");
    assert_eq!(lowered, debt, "nothing was raised or added");
    let fewer: Counts = [(key("a.rs", "spacing-literal"), 1)].into_iter().collect();
    let (p, lowered) = compare(&fewer, &debt);
    assert_eq!(p.len(), 2, "{p:?}");
    assert_eq!(lowered.get(&key("a.rs", "spacing-literal")), Some(&1));
    assert_eq!(lowered.get(&key("b.rs", "banned-copy")), Some(&0));
    assert!(
        !render_debt(&lowered).contains("banned-copy"),
        "a zero entry is dropped"
    );
}

#[test]
fn the_debt_file_round_trips() {
    let text = "# note\n\n[\"src/a.rs\"]\nbanned-copy = 2\nspacing-literal = 5\n\n[\"src/b.rs\"]\ncolour-literal = 1\n";
    let parsed = parse_debt(text).unwrap();
    assert_eq!(parse_debt(&render_debt(&parsed)).unwrap(), parsed);
    assert!(parse_debt("[\"a.rs\"]\nmade-up = 1\n").is_err());
    assert!(parse_debt("[\"a.rs\"]\nbanned-copy = many\n").is_err());
}
