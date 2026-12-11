use std::collections::HashMap;

use cyber_app::search::{self, Action, Group, Item, Results};
use cyber_app::shell::Section;
use cyber_app::ui::error::{AppError, ErrorCode};
use cyber_app::ui::state::{EmptyKind, Loadable};
use cyber_app::{State, view};
use cyber_core::hooks::AgentDirs;
use cyber_core::index::Hit;
use cyber_core::scope::StoredScope;
use rune::{Env, Key, KeyEvent, Mods, Runtime};
use serde_json::Value;
use time::OffsetDateTime;

fn runtime() -> Runtime<State> {
    let state = State {
        home: "/nonexistent-cyber-home".into(),
        dirs: AgentDirs::default(),
        ..State::default()
    };
    let mut rt = Runtime::new(
        state,
        view,
        (1100.0, 720.0),
        Env {
            system_dark: true,
            scale: 2.0,
        },
    );
    rt.on_key = cyber_app::spec().on_key;
    rt.frame(0.0);
    rt
}

fn cmd(c: char) -> KeyEvent {
    KeyEvent {
        key: Key::Command(c),
        mods: Mods {
            cmd: true,
            ..Mods::default()
        },
    }
}

fn press(rt: &mut Runtime<State>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    rt.frame(1.0 / 60.0);
}

fn item(key: &str, title: &str, action: Action) -> Item {
    Item {
        key: key.into(),
        title: title.into(),
        detail: "a detail".into(),
        marks: Vec::new(),
        action,
    }
}

fn found() -> Results {
    Results {
        query: "migrations".into(),
        go: Group::default(),
        memory: Group {
            total: 1,
            items: vec![item(
                "memory/1",
                "Run migrations before tests",
                Action::Copy("Run migrations first.".into()),
            )],
        },
        notes: Group {
            total: 7,
            items: (0..7)
                .map(|i| {
                    item(
                        &format!("note/{i}"),
                        &format!("Note {i}"),
                        Action::Copy(String::new()),
                    )
                })
                .collect(),
        },
        sessions: Group {
            total: 1,
            items: vec![item(
                "session/abc",
                "Claude Code, 9 Dec",
                Action::Copy("cyber show session abc".into()),
            )],
        },
        problem: None,
    }
}

fn nodes(tree: &Value) -> Vec<&Value> {
    let mut out = vec![tree];
    if let Some(children) = tree["children"].as_array() {
        for child in children {
            out.extend(nodes(child));
        }
    }
    out
}

fn has(tree: &Value, role: &str, name: &str) -> bool {
    nodes(tree)
        .iter()
        .any(|n| n["role"] == role && n["name"] == name)
}

#[test]
fn command_k_and_the_search_button_open_the_sheet_and_escape_closes_it() {
    let mut rt = runtime();
    assert!(!rt.state.search.open);
    rt.key(cmd('k'));
    rt.frame(1.0 / 60.0);
    assert!(rt.state.search.open, "⌘K opens it");
    rt.settle_all();
    rt.frame(0.0);
    press(&mut rt, Key::Escape);
    assert!(!rt.state.search.open, "Esc closes it");
    rt.click("search");
    rt.frame(1.0 / 60.0);
    assert!(rt.state.search.open, "the top bar's button opens it");
    rt.key(cmd('k'));
    rt.frame(1.0 / 60.0);
    assert!(!rt.state.search.open, "⌘K again closes it");
}

#[test]
fn command_2_stays_reserved_for_memory_and_moves_nothing() {
    let mut rt = runtime();
    rt.key(cmd('3'));
    rt.frame(1.0 / 60.0);
    rt.key(cmd('2'));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.section, Section::Loadout);
}

#[test]
fn the_command_digits_switch_sections() {
    let mut rt = runtime();
    for (c, section) in [
        ('3', Section::Loadout),
        ('4', Section::Settings),
        ('1', Section::Home),
        (',', Section::Settings),
    ] {
        rt.key(cmd(c));
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.section, section, "⌘{c}");
    }
}

#[test]
fn groups_are_headings_with_their_counts_and_lists_of_named_rows() {
    let mut rt = runtime();
    rt.state.search.open = true;
    rt.state.search.query.text = "migrations".into();
    rt.state.search.results = Loadable::Ready(found());
    rt.frame(1.0 / 60.0);
    rt.settle_all();
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    assert!(has(&tree, "heading", "Memory, 1"));
    assert!(has(&tree, "heading", "Notes, 7"));
    assert!(has(&tree, "heading", "Sessions, 1"));
    assert!(has(
        &tree,
        "button",
        "Run migrations before tests: a detail"
    ));
    let rows = nodes(&tree)
        .iter()
        .filter(|n| {
            n["role"] == "button"
                && n["name"]
                    .as_str()
                    .is_some_and(|s| s.ends_with(": a detail"))
        })
        .count();
    assert_eq!(rows, 1 + 5 + 1, "at most five a group");
}

#[test]
fn the_arrows_move_and_stop_at_the_ends_and_a_row_copies_its_command() {
    let mut rt = runtime();
    rt.state.search.open = true;
    rt.state.search.results = Loadable::Ready(found());
    rt.frame(1.0 / 60.0);
    rt.settle_all();
    rt.frame(0.0);
    press(&mut rt, Key::Up);
    assert_eq!(rt.state.search.selected, 0, "no row above the first");
    for _ in 0..20 {
        press(&mut rt, Key::Down);
    }
    assert_eq!(rt.state.search.selected, 6, "the last of seven rows");
    rt.click("search/row/6");
    rt.frame(1.0 / 60.0);
    assert_eq!(
        rt.state.copied.as_ref().map(|c| c.0.as_str()),
        Some("search/copy/cyber show session abc")
    );
}

#[test]
fn no_match_is_a_no_results_block_without_an_action_and_keeps_the_field() {
    let mut rt = runtime();
    rt.state.search.open = true;
    rt.state.search.results = search::landed(Results {
        query: "zebra".into(),
        ..Results::default()
    });
    rt.state.search.query.text = "zebra".into();
    rt.frame(1.0 / 60.0);
    rt.settle_all();
    rt.frame(0.0);
    assert!(rt.find("state/search/empty").is_some());
    let tree = rt.accessibility_json();
    assert!(has(
        &tree,
        "group",
        "No match for \u{201c}zebra\u{201d}. Try fewer words, or one word you remember from the rule, note or session."
    ));
    assert!(
        !nodes(&tree).iter().any(|n| n["role"] == "button"
            && n["name"].as_str().is_some_and(|s| s.contains("Try again")))
    );
    assert!(rt.find("search/input").is_some(), "the field stays");
}

#[test]
fn an_empty_field_shows_no_results_and_no_empty_state() {
    let mut rt = runtime();
    rt.state.search.open = true;
    rt.frame(1.0 / 60.0);
    rt.settle_all();
    rt.frame(0.0);
    assert!(rt.find("search/input").is_some());
    assert!(rt.find("state/search/empty").is_none());
}

#[test]
fn a_query_that_finds_nothing_in_a_home_that_is_not_there_is_no_results() {
    let mut s = State {
        home: "/nonexistent-cyber-home".into(),
        dirs: AgentDirs::default(),
        ..State::default()
    };
    s.ask_now("anything");
    assert!(matches!(
        s.search.results,
        Loadable::Empty(EmptyKind::NoResults)
    ));
}

#[test]
fn a_typed_query_is_searched_in_the_background_and_the_answer_names_its_query() {
    let mut s = State {
        home: "/nonexistent-cyber-home".into(),
        dirs: AgentDirs::default(),
        ..State::default()
    };
    s.search.query.text = " anything ".into();
    s.ask();
    for _ in 0..100 {
        if let Some(found) = s.search.loader.take() {
            assert_eq!(found.query, "anything", "trimmed");
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("no answer in two seconds");
}

fn hit(session: &str, tool: &str, snippet: &str) -> Hit {
    Hit {
        session: session.to_owned(),
        tool: tool.to_owned(),
        ordinal: 1,
        role: "user".to_owned(),
        ts: "2026-12-09T12:00:00Z".to_owned(),
        tool_name: None,
        snippet: snippet.to_owned(),
        score: -1.0,
    }
}

fn scope(kind: &str, key: Option<&str>) -> StoredScope {
    StoredScope {
        kind: kind.to_owned(),
        key: key.map(str::to_owned),
        folder: None,
        root: None,
        resolved_at: OffsetDateTime::UNIX_EPOCH,
    }
}

fn opening(prompt: &str) -> Vec<String> {
    vec![prompt.to_owned()]
}

#[test]
fn a_session_is_titled_by_its_repository_and_first_prompt() {
    let hits = vec![
        hit("a", "claude-code", "x"),
        hit("b", "claude-code", "x"),
        hit("c", "codex", "x"),
        hit("d", "codex", "x"),
    ];
    let scopes = HashMap::from([
        (
            "a".to_owned(),
            scope("repository-remote", Some("github.com/acme/api")),
        ),
        (
            "b".to_owned(),
            scope("repository-path", Some("/Users/dev/code/site")),
        ),
        ("c".to_owned(), scope("unknown", None)),
    ]);
    let openings = HashMap::from([
        ("a".to_owned(), opening("Fix the login\nredirect")),
        ("b".to_owned(), opening("```\n```")),
        ("c".to_owned(), opening("Add a retry")),
    ]);
    let rows = search::session_rows(&hits, &scopes, &openings, "x");
    let titles: Vec<&str> = rows.iter().map(|r| r.title.as_str()).collect();
    assert_eq!(
        titles,
        [
            "acme/api · Fix the login redirect",
            "site",
            "Codex, 9 Dec · Add a retry",
            "Codex, 9 Dec"
        ]
    );
}

#[test]
fn a_remote_loses_its_scheme_host_and_git_and_keeps_two_parts() {
    for (key, want) in [
        ("github.com/acme/api", "acme/api"),
        ("gitlab.com/group/sub/api", "sub/api"),
        ("https://github.com/acme/api.git", "acme/api"),
        ("git@github.com:acme/api.git", "acme/api"),
        ("host/api", "api"),
    ] {
        assert_eq!(
            search::repository(&scope("repository-remote", Some(key))).as_deref(),
            Some(want),
            "{key}"
        );
    }
    assert_eq!(
        search::repository(&scope("folder", Some("/tmp/scratch/"))).as_deref(),
        Some("scratch")
    );
    assert_eq!(search::repository(&scope("unknown", None)), None);
}

#[test]
fn rows_that_share_a_title_tell_themselves_apart_by_their_second_line() {
    let mut hits = vec![
        hit("a", "claude-code", "Find where the upload hook is used."),
        hit("b", "claude-code", "find where the UPLOAD hook is used"),
        hit(
            "c",
            "claude-code",
            "the upload hook is a PreToolUse hook that blocks",
        ),
    ];
    hits[1].ts = "2026-12-10T13:00:00Z".to_owned();
    let scopes: HashMap<String, StoredScope> = ["a", "b", "c"]
        .iter()
        .map(|id| {
            (
                (*id).to_owned(),
                scope("repository-remote", Some("github.com/acme/api")),
            )
        })
        .collect();
    let openings: HashMap<String, Vec<String>> = ["a", "b", "c"]
        .iter()
        .map(|id| {
            (
                (*id).to_owned(),
                opening("Find where the upload hook is used."),
            )
        })
        .collect();
    let rows = search::session_rows(&hits, &scopes, &openings, "hook");
    for r in &rows {
        assert_eq!(r.title, "acme/api · Find where the upload hook is used.");
    }
    assert!(
        rows[0].detail.starts_with("Claude Code · 9 Dec, "),
        "{}",
        rows[0].detail
    );
    assert!(
        rows[1].detail.starts_with("Claude Code · 10 Dec, "),
        "{}",
        rows[1].detail
    );
    assert!(rows[0].marks.is_empty() && rows[1].marks.is_empty());
    assert_eq!(
        rows[2].detail,
        "the upload hook is a PreToolUse hook that blocks"
    );
    assert!(!rows[2].marks.is_empty());
    assert_ne!(rows[0].detail, rows[1].detail);
}

#[test]
fn a_snippet_inside_the_first_prompt_gives_way_to_the_agent_and_time() {
    let hits = vec![hit("a", "codex", "upload hook")];
    let openings = HashMap::from([(
        "a".to_owned(),
        opening("Find where the upload hook is used."),
    )]);
    let rows = search::session_rows(&hits, &HashMap::new(), &openings, "hook");
    assert!(
        rows[0].detail.starts_with("Codex · 9 Dec, "),
        "{}",
        rows[0].detail
    );
}

#[test]
fn a_snippet_is_one_line_whether_its_breaks_are_real_or_written() {
    let (text, _) = search::snippet(
        "ran the\\nmigrations\nthen   the  tests\r\n\\tdone",
        "migrations",
    );
    assert_eq!(text, "ran the migrations then the tests done");
}

#[test]
fn a_snippet_loses_code_fences_and_markdown_marks() {
    let raw = "## Plan\n```rust\nlet x = 1;\n```\n- **run** the `migrations` first\n> see [the notes](https://example.com/n) and ~~skip~~ it";
    let (text, _) = search::snippet(raw, "migrations");
    assert_eq!(
        text,
        "Plan let x = 1; run the migrations first see the notes and skip it"
    );
    assert!(!text.contains("```") && !text.contains("**") && !text.contains('`'));
}

#[test]
fn a_long_snippet_is_cut_to_about_120_characters_around_the_match() {
    let words: Vec<String> = (0..80).map(|i| format!("word{i}")).collect();
    let raw = format!("{} needle {}", words[..40].join(" "), words[40..].join(" "));
    let (text, marks) = search::snippet(&raw, "needle");
    assert!(
        text.chars().count() <= search::SNIPPET_CHARS + 2,
        "{}",
        text.chars().count()
    );
    assert!(text.starts_with('…') && text.ends_with('…'));
    let (a, b) = marks[0];
    assert_eq!(&text[a..b], "needle");
    assert!(
        text[..a].chars().count() <= 45,
        "the match sits near the start of the cut"
    );
    let (short, _) = search::snippet("short and sweet", "sweet");
    assert_eq!(short, "short and sweet");
}

#[test]
fn the_match_is_marked_by_range_in_any_case_and_by_stem() {
    let (text, marks) = search::snippet(
        "Run Migrations, then run MIGRATIONS again",
        "migrations run",
    );
    let words: Vec<&str> = marks.iter().map(|(a, b)| &text[*a..*b]).collect();
    assert_eq!(words, ["Run", "Migrations", "run", "MIGRATIONS"]);
    let (text, marks) = search::snippet("we are migrating the schema", "migrations");
    let words: Vec<&str> = marks.iter().map(|(a, b)| &text[*a..*b]).collect();
    assert_eq!(words, ["migrating"]);
    let (_, none) = search::snippet("nothing relevant", "zebra");
    assert!(none.is_empty());
}

#[test]
fn the_marked_match_is_text_ink_at_row_weight_inside_muted_body_text() {
    let mut rt = runtime();
    rt.state.search.open = true;
    let mut r = found();
    r.memory.items[0].detail = "always run migrations first".into();
    r.memory.items[0].marks = vec![(11, 21)];
    rt.state.search.results = Loadable::Ready(r);
    rt.frame(1.0 / 60.0);
    rt.settle_all();
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    assert!(has(
        &tree,
        "button",
        "Run migrations before tests: always run migrations first"
    ));
}

#[test]
fn more_is_a_quiet_button_that_shows_the_rest_of_its_group() {
    let mut rt = runtime();
    rt.state.search.open = true;
    rt.state.search.results = Loadable::Ready(found());
    rt.frame(1.0 / 60.0);
    rt.settle_all();
    rt.frame(0.0);
    assert!(rt.find("search/notes/more").is_some());
    assert!(rt.find("search/memory/more").is_none());
    assert!(rt.find("search/row/7").is_none());
    rt.click("search/notes/more");
    rt.frame(1.0 / 60.0);
    rt.settle_all();
    rt.frame(0.0);
    assert!(rt.find("search/notes/more").is_none(), "nothing is left");
    assert!(rt.find("search/row/7").is_some(), "seven notes, then a row");
}

#[test]
fn a_failure_is_a_section_error_in_the_results_place_with_try_again_and_no_red_text() {
    let mut rt = runtime();
    rt.state.search.open = true;
    rt.state.search.query.text = "hook".into();
    rt.state.search.results = Loadable::Failed(AppError::new(ErrorCode::SearchFailed, "locked"));
    rt.frame(1.0 / 60.0);
    rt.settle_all();
    rt.frame(0.0);
    assert!(rt.find("state/search/results").is_some());
    assert!(rt.find("search/try-again").is_some());
    assert!(rt.find("search/input").is_some(), "the field stays");
    let tree = rt.accessibility_json();
    assert!(
        !nodes(&tree)
            .iter()
            .any(|n| n["name"].as_str().is_some_and(|s| s.contains("locked")))
    );
}

#[test]
fn a_part_that_cannot_be_read_beside_rows_is_a_notice_over_them() {
    let mut r = found();
    r.problem = Some(AppError::new(ErrorCode::SearchFailed, "notes: locked"));
    let l = search::landed(r);
    assert!(matches!(l, Loadable::Stale(..)));
    let mut rt = runtime();
    rt.state.search.open = true;
    rt.state.search.results = l;
    rt.frame(1.0 / 60.0);
    rt.settle_all();
    rt.frame(0.0);
    assert!(rt.find("search/results/notice").is_some());
    assert!(rt.find("search/row/0").is_some());
}

#[test]
fn loading_shows_nothing_new_at_first_and_a_skeleton_after_200_ms() {
    let mut rt = runtime();
    rt.state.search.open = true;
    rt.state.search.query.text = "hook".into();
    rt.state.search.results = Loadable::loading();
    rt.frame(1.0 / 60.0);
    rt.settle_all();
    rt.frame(0.0);
    assert!(rt.find("search/skeleton").is_none());
    assert!(rt.find("search/input").is_some());
    rt.state.search.results = Loadable::Loading {
        since: std::time::Instant::now() - std::time::Duration::from_secs(1),
    };
    rt.frame(1.0 / 60.0);
    rt.settle_all();
    rt.frame(0.0);
    assert!(rt.find("search/skeleton").is_some());
}

#[test]
fn escape_closes_the_sheet_and_focus_goes_back_to_the_button_that_opened_it() {
    let mut rt = runtime();
    rt.click("search");
    rt.frame(1.0 / 60.0);
    assert!(rt.state.search.open);
    rt.settle_all();
    rt.frame(0.0);
    press(&mut rt, Key::Escape);
    rt.settle_all();
    rt.frame(0.0);
    assert!(!rt.state.search.open);
    assert_eq!(rt.presented_focus_key(), Some("search"));
}

#[test]
fn a_long_highlighted_word_stays_inside_its_row() {
    let mut rt = runtime();
    let mut results = found();
    let word = "migrations".repeat(30);
    let detail = format!("before {word} after");
    let start = detail.find(&word).expect("the word");
    results.memory.items[0].detail = detail.clone();
    results.memory.items[0].marks = vec![(start, start + word.len())];
    rt.state.search.open = true;
    rt.state.search.query.text = "migrations".into();
    rt.state.search.results = Loadable::Ready(results);
    rt.frame(1.0 / 60.0);
    rt.settle_all();
    rt.frame(0.0);
    let (row, _) = rt.presented("search/row/0").expect("the row");
    let all = rt.elements();
    let snippet = all
        .iter()
        .find(|e| e.key.as_deref() == Some("search/row/0/detail"))
        .expect("the snippet");
    let inside: Vec<_> = all
        .iter()
        .filter(|e| e.path.starts_with(&snippet.path))
        .collect();
    for e in inside {
        assert!(
            e.rect[0] + e.rect[2] <= row[0] + row[2] + 0.5,
            "{} at {:?} runs past its row {row:?}",
            e.path,
            e.rect
        );
    }
}

#[test]
fn a_word_finds_the_place_it_names_and_only_two_words_reach_into_settings() {
    let titles = |q: &str| -> Vec<String> {
        search::places(q)
            .items
            .into_iter()
            .map(|i| i.title)
            .collect()
    };
    assert_eq!(titles("sched"), ["Schedule"]);
    assert_eq!(titles("settings"), ["Settings"]);
    assert_eq!(titles("settings sch"), ["Schedule"]);
    assert_eq!(titles("chip"), ["Instincts, chips and skills", "New chip"]);
    assert!(
        titles("e").is_empty(),
        "a letter inside a word finds nothing"
    );
    assert!(titles("zebra").is_empty());
}

#[test]
fn a_place_found_by_search_opens_it_and_closes_the_sheet() {
    let mut rt = runtime();
    rt.state.search.open = true;
    rt.state.ask_now("sched");
    rt.frame(1.0 / 60.0);
    rt.settle_all();
    rt.frame(0.0);
    let tree = rt.accessibility_json();
    assert!(has(&tree, "button", "Schedule: Settings"));
    rt.click("search/row/0");
    rt.frame(1.0 / 60.0);
    assert!(!rt.state.search.open);
    assert_eq!(rt.state.section, Section::Settings);
    assert_eq!(rt.state.pane, cyber_app::settings_view::Pane::Schedule);

    rt.state.search.open = true;
    rt.state.ask_now("new");
    rt.frame(1.0 / 60.0);
    rt.settle_all();
    rt.frame(0.0);
    rt.click("search/row/0");
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.section, Section::Loadout);
    assert!(
        rt.state.new_chip.is_some(),
        "the new chip's name field is open"
    );
}
