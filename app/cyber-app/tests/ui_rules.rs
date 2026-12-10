#![allow(clippy::disallowed_methods)]

use cyber_app::{State, view};
use cyber_core::hooks::AgentDirs;
use rune::{Env, Runtime};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

const RULES: [&str; 8] = [
    "banned-copy",
    "colour-literal",
    "spacing-literal",
    "state-token",
    "scene-coverage",
    "scene-copy",
    "scene-primary",
    "scene-state-key",
];

const SCREENS: [&str; 4] = ["home", "search", "loadout", "settings"];

const KINDS: [&str; 3] = ["loading", "empty", "error"];

const SPACING: [&str; 8] = [
    ".gap(",
    ".padding(",
    ".px(",
    ".py(",
    ".h(",
    ".w(",
    ".height(",
    ".width(",
];

const DRAWINGS: [&str; 4] = [
    "src/ui/map.rs",
    "src/ui/dotmatrix.rs",
    "src/ui/coverage.rs",
    "src/ui/chip_mark.rs",
];

const BANNED: [&str; 7] = [
    "nothing yet",
    "nothing here",
    "nothing found",
    "no data",
    "no results found",
    "empty",
    "cyber hit a problem",
];

const BANNED_STARTS: [&str; 3] = ["copy command", "oops", "looks like"];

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
    BANNED.contains(&l.as_str()) || BANNED_STARTS.iter().any(|p| l.starts_with(p))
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

fn state_token(line: &str) -> bool {
    let bytes = line.as_bytes();
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let mut from = 0;
    while let Some(at) = line[from..].find('.') {
        let dot = from + at;
        from = dot + 1;
        let rest = &line[from..];
        let Some(field) = ["ok", "warn", "bad"]
            .into_iter()
            .find(|f| rest.starts_with(f))
        else {
            continue;
        };
        let after = bytes.get(from + field.len()).copied();
        let before = dot.checked_sub(1).and_then(|i| bytes.get(i)).copied();
        if before.is_some_and(word) && !after.is_some_and(|c| word(c) || c == b'(') {
            return true;
        }
    }
    false
}

fn number_literal(arg: &str) -> bool {
    let a = arg.trim();
    a.trim_start_matches('-')
        .starts_with(|c: char| c.is_ascii_digit())
        && a.trim_start_matches('-')
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == '_')
        && a.parse::<f64>() != Ok(0.0)
}

fn scan(path: &str, source: &str) -> Vec<Hit> {
    let mut hits = Vec::new();
    let colours_ok = ["src/tokens.rs", "src/ui/icons.rs", "src/ui/map.rs"].contains(&path);
    let state_ok = path == "src/ui/state.rs";
    let spacing_ok = path == "src/tokens.rs" || DRAWINGS.contains(&path);
    for (line, text) in code_of(source) {
        let mut hit = |rule| hits.push(Hit { rule, line });
        if literals(&text).iter().any(|l| banned(l)) {
            hit("banned-copy");
        }
        if !state_ok && state_token(&text) {
            hit("state-token");
        }
        if !colours_ok
            && ["hex(", "Color::", ".alpha("]
                .iter()
                .any(|needle| text.contains(needle))
        {
            hit("colour-literal");
        }
        if !spacing_ok {
            for call in SPACING {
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

fn scene_names(lib: &str) -> Vec<String> {
    let from = lib.find("scenes: &[").unwrap_or(0);
    let to = lib[from..].find("setup:").map_or(lib.len(), |i| from + i);
    lib[from..to]
        .lines()
        .filter_map(|l| {
            let rest = l.trim().strip_prefix("(\"")?;
            let (name, after) = rest.split_once('"')?;
            after.starts_with(',').then(|| name.to_owned())
        })
        .collect()
}

fn missing_scenes(names: &[String]) -> usize {
    SCREENS
        .iter()
        .flat_map(|screen| KINDS.iter().map(move |kind| format!("{screen}-{kind}")))
        .filter(|want| !names.contains(want))
        .count()
}

struct Seen<'a> {
    node: &'a Value,
    in_modal: bool,
}

fn nodes_of(tree: &Value) -> Vec<Seen<'_>> {
    fn go<'a>(n: &'a Value, in_modal: bool, out: &mut Vec<Seen<'a>>) {
        let modal = in_modal
            || n["states"]
                .as_array()
                .is_some_and(|s| s.iter().any(|v| v == "modal"));
        out.push(Seen {
            node: n,
            in_modal: modal,
        });
        for c in n["children"].as_array().into_iter().flatten() {
            go(c, modal, out);
        }
    }
    let mut out = Vec::new();
    go(tree, false, &mut out);
    out
}

fn judge(scene: &str, tree: &Value, primaries: &BTreeSet<String>) -> Vec<&'static str> {
    let seen = nodes_of(tree);
    let mut hits = Vec::new();
    for s in &seen {
        for field in ["name", "value", "description", "placeholder"] {
            if s.node[field].as_str().is_some_and(banned) {
                hits.push("scene-copy");
            }
        }
    }
    let mine: Vec<&Seen> = seen
        .iter()
        .filter(|s| {
            s.node["key"]
                .as_str()
                .is_some_and(|k| primaries.contains(k))
        })
        .collect();
    let counted = if seen.iter().any(|s| s.in_modal) {
        mine.iter().filter(|s| s.in_modal).count()
    } else {
        mine.len()
    };
    if counted > 1 && scene != "parts" {
        hits.push("scene-primary");
    }
    let wants_state = scene.ends_with("-empty") || scene.ends_with("-error");
    if wants_state
        && !seen.iter().any(|s| {
            s.node["key"]
                .as_str()
                .is_some_and(|k| k.starts_with("state/"))
        })
    {
        hits.push("scene-state-key");
    }
    hits
}

fn walk(scene: &str, build: fn(&mut State)) -> Vec<&'static str> {
    let mut state = State {
        home: "/nonexistent-cyber-home".into(),
        dirs: AgentDirs::default(),
        ..State::default()
    };
    build(&mut state);
    let size = if scene == "parts" {
        (1440.0, 1000.0)
    } else {
        (1100.0, 720.0)
    };
    cyber_app::ui::button::watch_primaries();
    let mut rt = Runtime::new(
        state,
        view,
        size,
        Env {
            system_dark: true,
            scale: 1.0,
        },
    );
    rt.frame(0.0);
    let primaries: BTreeSet<String> = cyber_app::ui::button::take_primaries()
        .into_iter()
        .collect();
    judge(scene, &rt.accessibility_json(), &primaries)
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
         # `UI_DEBT_RESET=1` writes what the run found, for a change to the rule set only.\n\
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
    let lib = std::fs::read_to_string(root.join("src/lib.rs")).unwrap();
    for _ in 0..missing_scenes(&scene_names(&lib)) {
        hits.push((
            "src/lib.rs".to_owned(),
            Hit {
                rule: "scene-coverage",
                line: 0,
            },
        ));
    }
    for (name, build) in cyber_app::spec().scenes {
        for rule in walk(name, *build) {
            hits.push((format!("scene/{name}"), Hit { rule, line: 0 }));
        }
    }
    let actual = count(&hits);
    let debt_path = root.join("ui-debt.toml");
    if std::env::var_os("UI_DEBT_RESET").is_some() {
        std::fs::write(&debt_path, render_debt(&actual)).unwrap();
        return;
    }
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
fn banned_copy_is_a_literal_that_is_the_phrase_or_starts_with_one() {
    let src = "let a = \"Nothing yet\";\nlet b = \"Oops, that broke\";\nlet c = \"Looks like nothing\";\nlet d = \"No data for this week\";\nlet e = button(t, k, \"Copy command: Set up\", false);\nlet f = \"Empty\";\nlet g = \"Nothing yet to keep\";\nlet h = \"Nothing waits here\";\nlet i = \"Cyber hit a problem\";\nlet j = \"nothing found\";\n";
    assert_eq!(
        rules_in("src/x.rs", src),
        [
            ("banned-copy", 1),
            ("banned-copy", 2),
            ("banned-copy", 3),
            ("banned-copy", 5),
            ("banned-copy", 6),
            ("banned-copy", 9),
            ("banned-copy", 10),
        ]
    );
}

#[test]
fn state_token_is_t_ok_warn_or_bad_outside_the_state_file() {
    let src = "text(a).color(t.bad);\ntext(a).color(tokens.warn);\nlet c = t.ok;\ntext(a).color(t.text);\nlet r = read().ok();\nlet s = t.okay;\n";
    assert_eq!(
        rules_in("src/x.rs", src),
        [("state-token", 1), ("state-token", 2), ("state-token", 3)]
    );
    assert!(rules_in("src/ui/state.rs", src).is_empty());
}

#[test]
fn colour_literals_are_hex_color_paths_and_alpha_outside_tokens_icons_and_the_map() {
    let src = "let c = Color::rgb(1, 2, 3);\nlet d = hex(\"#fff\");\nlet e = Color::TRANSPARENT;\nlet f = ink.alpha(0.3);\nlet g = t.text;\n";
    assert_eq!(
        rules_in("src/home.rs", src),
        [
            ("colour-literal", 1),
            ("colour-literal", 2),
            ("colour-literal", 3),
            ("colour-literal", 4)
        ]
    );
    for exempt in ["src/tokens.rs", "src/ui/icons.rs", "src/ui/map.rs"] {
        assert!(rules_in(exempt, src).is_empty(), "{exempt}");
    }
}

#[test]
fn spacing_literals_are_numbers_in_the_eight_spacing_methods() {
    let src = "col().gap(8.0).px(space::M).py(14.0).padding(0.0).padding(space::L);\nrow().gap(GAP);\nrow().px( 20 );\nel().h(28.0).w(1.0).height(14.0).width(220.0);\nel().h(H).w(space::M);\n";
    assert_eq!(
        rules_in("src/home.rs", src),
        [
            ("spacing-literal", 1),
            ("spacing-literal", 1),
            ("spacing-literal", 3),
            ("spacing-literal", 4),
            ("spacing-literal", 4),
            ("spacing-literal", 4),
            ("spacing-literal", 4),
        ]
    );
    assert!(rules_in("src/ui/map.rs", src).is_empty());
    assert!(rules_in("src/tokens.rs", src).is_empty());
}

#[test]
fn a_screen_needs_a_loading_an_empty_and_an_error_scene() {
    let lib = "x\n        scenes: &[\n            (\"home\", |s| {\n            }),\n            (\"home-loading\", |s| {\n            }),\n            (\"home-error\", |s| failed_scene(s)),\n            (\"search-empty\", instincts_scene),\n        ],\n        setup: None,\n        (\"loadout-error\", |s| {})\n";
    let names = scene_names(lib);
    assert_eq!(
        names,
        ["home", "home-loading", "home-error", "search-empty"]
    );
    assert_eq!(missing_scenes(&names), 12 - 3);
}

fn tree(children: Vec<Value>) -> Value {
    serde_json::json!({"role": "group", "children": children})
}

fn button(key: &str, name: &str) -> Value {
    serde_json::json!({"role": "button", "key": key, "name": name})
}

#[test]
fn the_walk_fails_banned_words_in_names_and_a_second_primary() {
    let keys: BTreeSet<String> = ["a", "b"].map(str::to_owned).into();
    let ok = tree(vec![button("a", "Save"), button("c", "Cancel")]);
    assert!(judge("home", &ok, &keys).is_empty());
    let two = tree(vec![button("a", "Save"), button("b", "Keep")]);
    assert_eq!(judge("home", &two, &keys), ["scene-primary"]);
    assert!(
        judge("parts", &two, &keys).is_empty(),
        "parts shows them all"
    );
    let words = tree(vec![
        button("c", "Copy command: Set up"),
        serde_json::json!({"role": "label", "name": "Nothing yet"}),
        serde_json::json!({"role": "label", "name": "Nothing waits here"}),
    ]);
    assert_eq!(judge("home", &words, &keys), ["scene-copy", "scene-copy"]);
}

#[test]
fn an_open_dialog_counts_only_its_own_primary() {
    let keys: BTreeSet<String> = ["page", "sheet"].map(str::to_owned).into();
    let open = tree(vec![
        button("page", "Save"),
        serde_json::json!({"role": "dialog", "states": ["modal"], "children": [button("sheet", "Keep")]}),
    ]);
    assert!(judge("loadout-sheet-save", &open, &keys).is_empty());
}

#[test]
fn an_empty_or_error_scene_needs_a_state_block() {
    let keys = BTreeSet::new();
    let bare = tree(vec![button("x", "Go")]);
    assert_eq!(judge("home-error", &bare, &keys), ["scene-state-key"]);
    assert_eq!(judge("search-empty", &bare, &keys), ["scene-state-key"]);
    assert!(judge("home", &bare, &keys).is_empty());
    let kept = tree(vec![
        serde_json::json!({"role": "alert", "key": "state/home"}),
    ]);
    assert!(judge("home-error", &kept, &keys).is_empty());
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
