use cyber_core::changes::{Ended, Health};
use cyber_core::config::Config;
use cyber_core::coverage::{self, AgentRate, Coverage, Measure, Rate, Reason};
use cyber_core::hooks::AgentDirs;
use cyber_core::lessons::Lesson;
use time::format_description::well_known::Rfc3339;
use time::macros::datetime;
use time::{Duration, OffsetDateTime};

use crate::activity::{Activity, Filter, Who};
use crate::data::{
    self, Checked, FolderState, HomeData, Hooks, Inputs, MissRow, Overview, Quote, Reach,
    Repository, Retirement, RuleRow, Rules, Tone, WorkspaceRow,
};
use crate::loadout_edit::Person;
use crate::memory::Phase;
use crate::shell::Section;
use crate::ui::error::{AppError, ErrorCode, classify_dream};
use crate::ui::state::Loadable;
use crate::{State, actions};

const SAMPLE_PERCENT_ELIGIBLE: usize = 214;
const SAMPLE_COVERED: usize = 211;

pub fn sample_now() -> OffsetDateTime {
    datetime!(2026-12-09 09:00 UTC)
}

fn coverage_of(eligible: usize, covered: usize) -> Coverage {
    let Measure::NotMeasured { mut coverage, .. } = coverage::measure(
        &Config::defaults_in(std::path::Path::new("/nonexistent-cyber-home")),
        None,
        &AgentDirs::default(),
        Duration::days(14),
        sample_now(),
    ) else {
        unreachable!("a home that is not there measures nothing");
    };
    coverage.eligible = eligible;
    coverage.covered = covered;
    coverage.rate = (eligible > 0).then(|| covered as f64 / eligible as f64);
    coverage.by_agent = vec![AgentRate {
        name: "claude-code".to_owned(),
        rate: Rate::of(eligible, covered),
    }];
    coverage
}

fn repository(name: &str, key: &str, sessions: usize, covered: usize) -> Repository {
    Repository {
        name: key.to_owned(),
        key: Some(key.to_owned()),
        label: name.to_owned(),
        detail: key.to_owned(),
        sessions,
        covered,
        folder: Some(format!("/Users/sample/code/{name}").into()),
        profile: Some("work".to_owned()),
        misses: Vec::new(),
        default_chip: None,
    }
}

fn rule(id: &str, title: &str, text: &str, origin: &str, places: &[&str]) -> RuleRow {
    RuleRow {
        id: id.to_owned(),
        title: title.to_owned(),
        rule: text.to_owned(),
        origin: origin.to_owned(),
        places: places.iter().map(|p| (*p).to_owned()).collect(),
        note: None,
        note_root: None,
        reach: Reach::Everywhere,
        why: None,
        created: sample_now() - Duration::days(1),
        kept_at: None,
        receipt: None,
        updated: sample_now(),
        quotes: Vec::new(),
        sessions: 0,
        from_you: false,
        kept_by: None,
        edited: false,
        checked: None,
        retired: None,
    }
}

fn workspace(name: &str, from_key: bool, state: FolderState) -> WorkspaceRow {
    WorkspaceRow {
        name: name.to_owned(),
        path: format!("/Users/sample/Code/{name}").into(),
        id: Some(format!("path-{name}")),
        from_key,
        state,
    }
}

pub fn overview(configure: impl FnOnce(&mut Inputs)) -> Overview {
    let cov = coverage_of(SAMPLE_PERCENT_ELIGIBLE, SAMPLE_COVERED);
    let scopes = std::collections::HashMap::new();
    let one = [workspace("notes", true, FolderState::Ready)];
    let mut inputs = Inputs::new(sample_now(), &cov, &scopes);
    inputs.workspaces = &one;
    configure(&mut inputs);
    let mut o = inputs.build();
    o.repositories = vec![
        repository("api", "github.com/acme/api", 23, 21),
        repository("web", "github.com/acme/web", 14, 14),
        repository("docs", "/Users/sample/code/docs", 6, 6),
    ];
    o.repositories_seen = o.repositories.len();
    o.hooks = Hooks {
        with_hook: 2,
        found: 2,
        missing: 0,
        tone: Tone::Ok,
    };
    o
}

fn show(s: &mut State, o: Overview) {
    s.section = Section::Home;
    s.paused = true;
    s.person = Person::present();
    s.read_at = Some(crate::shell::local_now());
    s.data = Loadable::Ready(HomeData::of(o));
    s.sync_map();
}

fn with_code(code: ErrorCode, detail: &str) -> Overview {
    let mut o = overview(|_| {});
    o.health.push(AppError::new(code, detail));
    o.status = data::problem_status(&o.health, sample_now(), &o.dream_at).expect("a code speaks");
    o.next_step = None;
    o
}

pub fn healthy(s: &mut State) {
    show(s, overview(|_| {}));
}

pub fn empty(s: &mut State) {
    let cov = coverage_of(0, 0);
    let scopes = std::collections::HashMap::new();
    let inputs = Inputs::new(sample_now(), &cov, &scopes);
    let mut o = inputs.build();
    o.next_step = Some(crate::ui::error::Action::of(
        "Set up hooks",
        crate::ui::error::ActionKind::SetUpHooks,
    ));
    show(s, o);
}

pub fn repository_panel(s: &mut State) {
    let mut o = overview(|_| {});
    let api = o.repositories[0].name.clone();
    o.repositories[0].misses = vec![
        MissRow {
            session: "01SAMPLEMISS0000000000001".to_owned(),
            started: sample_now() - Duration::hours(20),
            agent: "Claude Code".to_owned(),
            reason: Reason::HookError,
            why: Some("hook timed out after 30 s".to_owned()),
        },
        MissRow {
            session: "01SAMPLEMISS0000000000002".to_owned(),
            started: sample_now() - Duration::hours(44),
            agent: "Codex".to_owned(),
            reason: Reason::NoHookInstalled,
            why: None,
        },
    ];
    o.repositories[0].default_chip = Some("craft".to_owned());
    o.rules.waiting = vec![rule(
        "01SAMPLERULE000000000000A",
        "Run the formatter before committing",
        "Run cargo fmt before every commit; reviews flagged drift in three sessions.",
        "acme/api",
        &[&api],
    )];
    let mut kept = rule(
        "01SAMPLERULE000000000000B",
        "Name the branch before the first push",
        "Create the branch with its final name first.",
        "acme/api",
        &[&api],
    );
    kept.note = Some("Session log.md".to_owned());
    kept.kept_at = Some(sample_now());
    o.rules.kept = vec![kept];
    show(s, o);
    s.select_block(0);
}

pub fn code(s: &mut State, which: &str) {
    let o = match which {
        "hooks-missing" => {
            let mut o = with_code(
                ErrorCode::HooksMissing {
                    agents: vec!["Claude Code".to_owned(), "Codex".to_owned()],
                },
                "No hook was found for: Claude Code, Codex.",
            );
            o.hooks = Hooks {
                with_hook: 0,
                found: 2,
                missing: 0,
                tone: Tone::Bad,
            };
            o
        }
        "nightly-missed" => with_code(
            ErrorCode::NightlyMissed,
            "The last successful nightly run was at 2026-12-06 02:00.",
        ),
        "nightly-failed" => {
            let now = sample_now();
            let e = classify_dream("the model exited 1\nsecond line", now);
            with_code(e.code, &e.detail)
        }
        "usage-limit" => with_code(
            ErrorCode::NightlyUsageLimit {
                resets: Some(datetime!(2026-12-09 05:00 UTC)),
            },
            "You've hit your 5-hour limit, resets 5am",
        ),
        "hook-failing" => with_code(
            ErrorCode::HookFailing {
                count: 3,
                hook: "session start".to_owned(),
            },
            "3 runs of the session start hook ended in an error in the last 24 hours.",
        ),
        _ => with_code(
            ErrorCode::NightlyLate { overdue: false },
            "The last successful nightly run was at 2026-12-08 02:00.",
        ),
    };
    show(s, o);
}

pub fn needs(s: &mut State, which: &str) {
    let mut o = overview(|_| {});
    match which {
        "draft" => o.draft_need = Some(crate::data::DraftNeed::Draft),
        _ => o.draft_need = Some(crate::data::DraftNeed::Model(vec!["claude".to_owned()])),
    }
    show(s, o);
    s.home_view.tab = Some(crate::home::Tab::NeedsYou);
}

fn panel_week(o: &Overview, kept: (usize, usize)) -> crate::activity::Counts {
    crate::activity::Counts {
        kept_automatically: kept.0,
        kept_by_you: kept.1,
        dismissed: 4,
        waiting: o.rules.waiting.len(),
        ..crate::activity::Counts::default()
    }
}

const PANEL_DAYS: [(usize, usize, bool); 14] = [
    (6, 0, false),
    (9, 1, false),
    (4, 0, false),
    (11, 0, true),
    (13, 0, false),
    (12, 2, false),
    (7, 0, false),
    (10, 0, false),
    (8, 0, true),
    (14, 0, false),
    (5, 0, false),
    (12, 1, false),
    (9, 0, false),
    (10, 0, false),
];

fn panel_days() -> Vec<crate::ui::coverage::Day> {
    PANEL_DAYS
        .iter()
        .map(|(sessions, missed, kept_rule)| crate::ui::coverage::Day {
            sessions: (0..*sessions).map(|i| i >= *missed).collect(),
            kept_rule: *kept_rule,
        })
        .collect()
}

pub fn panel(s: &mut State, which: &str) {
    let mut o = match which {
        "needs" => {
            let mut o = overview(|_| {});
            o.rules.waiting = waiting_rules();
            o.draft_need = Some(crate::data::DraftNeed::Draft);
            o
        }
        "problem" => {
            let now = sample_now();
            let e = classify_dream("the model exited 1\nsecond line", now);
            with_code(e.code, &e.detail)
        }
        "fresh" => {
            let cov = coverage_of(0, 0);
            let scopes = std::collections::HashMap::new();
            Inputs::new(sample_now(), &cov, &scopes).build()
        }
        _ => {
            let mut o = overview(|_| {});
            o.rules.waiting.clear();
            o.health.clear();
            o.draft_need = None;
            o
        }
    };
    let week = panel_week(&o, if which == "fresh" { (0, 0) } else { (2, 1) });
    if which != "fresh" {
        o.days = panel_days();
        o.today = o.days.len() - 1;
    }
    s.paused = true;
    s.panel_scene = Some(crate::menubar::Glance::of(Some(&o), week));
}

pub fn checks(s: &mut State) {
    healthy(s);
    actions::sample_checks(s);
}

fn waiting_rules() -> Vec<RuleRow> {
    let mut first = rule(
        "01SAMPLERULE000000000000A",
        "Run the formatter before committing",
        "Run cargo fmt before every commit. Reviews flagged formatting drift in three sessions, and the checks fail on it, so a commit that is not formatted costs a round trip.",
        "acme/api",
        &["github.com/acme/api"],
    );
    first.note = Some("Craft.md".to_owned());
    first.note_root = Some("/Users/sample/Code/notes".into());
    first.reach = Reach::Workspace("notes".to_owned());
    first.why = Some("names a command: cargo fmt".to_owned());
    vec![
        first,
        rule(
            "01SAMPLERULE000000000000C",
            "Check the simulator count before booting one",
            "Two simulators is the limit on this Mac; list the booted ones first.",
            "from Claude Code's memory",
            &[],
        ),
        rule(
            "01SAMPLERULE000000000000D",
            "Name the branch before the first push",
            "Create the branch with its final name first.",
            "acme/web",
            &["github.com/acme/web"],
        ),
    ]
}

fn memory_quote(session: &str, days: i64, text: &str, project: &str) -> Quote {
    Quote {
        session: session.to_owned(),
        at: sample_now() - Duration::days(days),
        text: text.to_owned(),
        project: Some(project.to_owned()),
    }
}

fn kept_rule(
    id: &str,
    title: &str,
    text: &str,
    places: &[&str],
    days: i64,
    sessions: usize,
    quotes: Vec<Quote>,
) -> RuleRow {
    let at = sample_now() - Duration::days(days);
    let mut r = rule(id, title, text, "", places);
    r.created = at - Duration::days(1);
    r.updated = at;
    r.kept_at = Some(at);
    r.receipt = Some("01SAMPLERECEIPT00000000A".to_owned());
    r.kept_by = Some(cyber_core::lessons::Keeper::Person);
    r.sessions = sessions;
    r.from_you = true;
    r.quotes = quotes;
    r.checked = Some(Checked {
        confirmed: true,
        at: at - Duration::hours(20),
    });
    r
}

fn retired_rule(
    id: &str,
    title: &str,
    text: &str,
    places: &[&str],
    days: i64,
    how: Retirement,
) -> RuleRow {
    let at = sample_now() - Duration::days(days);
    let mut r = rule(id, title, text, "", places);
    r.created = at - Duration::days(3);
    r.updated = at;
    r.sessions = 2;
    r.from_you = true;
    r.retired = Some(how);
    if how == Retirement::Undone {
        r.kept_at = Some(at - Duration::days(1));
        r.kept_by = Some(cyber_core::lessons::Keeper::Person);
    }
    r
}

pub fn memory_rules() -> Rules {
    let api = "github.com/acme/api";
    let web = "github.com/acme/web";
    let mut first = kept_rule(
        "01SAMPLEMEMORY0000000001",
        "Run migrations before tests",
        "Run the database migrations before the test suite. A failing test on a fresh checkout usually means they were skipped, so the agent should run them first and not debug the test.",
        &[api],
        1,
        7,
        vec![
            memory_quote(
                "4f2a91c07be3",
                2,
                "no, run the migrations first",
                "acme/api",
            ),
            memory_quote("91be0d44a812", 4, "AGAIN. migrations. first.", "acme/api"),
            memory_quote(
                "c07d5ae92f10",
                5,
                "migrations before the tests, please",
                "acme/api",
            ),
        ],
    );
    first.origin = "api".to_owned();
    first.checked = Some(Checked {
        confirmed: true,
        at: sample_now() - Duration::hours(44),
    });
    let mut second = kept_rule(
        "01SAMPLEMEMORY0000000002",
        "Use pnpm here, never npm",
        "This repository uses pnpm. Install and run scripts with pnpm; npm writes a second lockfile.",
        &[web],
        2,
        3,
        vec![memory_quote(
            "7a3c11d9e0b2",
            3,
            "use pnpm, not npm",
            "acme/web",
        )],
    );
    second.origin = "web".to_owned();
    let third = kept_rule(
        "01SAMPLEMEMORY0000000003",
        "Never push straight to main",
        "Open a branch and a pull request; never push to main.",
        &[],
        4,
        5,
        vec![memory_quote(
            "b8e20f3a6c55",
            6,
            "don't push to main",
            "~/code",
        )],
    );
    let fourth = kept_rule(
        "01SAMPLEMEMORY0000000004",
        "Keep tests under tests/",
        "Put new integration tests in tests/, next to the existing ones.",
        &[api],
        6,
        2,
        vec![memory_quote(
            "0c9d7e51a3f8",
            8,
            "tests go in tests/",
            "acme/api",
        )],
    );
    let mut waiting_first = rule(
        "01SAMPLEMEMORY0000000005",
        "Name the branch before the first push",
        "Create the branch with its final name before the first push, so the pull request keeps it.",
        "web",
        &[web],
    );
    waiting_first.why = Some("names a command: git push".to_owned());
    waiting_first.sessions = 2;
    waiting_first.from_you = true;
    waiting_first.quotes = vec![memory_quote(
        "e41b6f0d22a7",
        1,
        "name the branch first, then push",
        "acme/web",
    )];
    let mut waiting_second = rule(
        "01SAMPLEMEMORY0000000006",
        "Check the simulator count before booting one",
        "Two simulators is the limit on this Mac; list the booted ones first.",
        "from Claude Code's memory",
        &[],
    );
    waiting_second.created = sample_now() - Duration::days(2);
    waiting_second.updated = sample_now() - Duration::days(2);
    let mut waiting_third = rule(
        "01SAMPLEMEMORY0000000007",
        "Run the formatter before committing",
        "Run cargo fmt before every commit; the checks fail on formatting drift.",
        "api",
        &[api],
    );
    waiting_third.note = Some("Craft.md".to_owned());
    waiting_third.note_root = Some("/Users/sample/Code/notes".into());
    waiting_third.reach = Reach::Workspace("notes".to_owned());
    waiting_third.why = Some("names a command: cargo fmt".to_owned());
    waiting_third.sessions = 3;
    waiting_third.from_you = true;
    waiting_third.created = sample_now() - Duration::days(3);
    waiting_third.updated = sample_now() - Duration::days(3);
    waiting_third.quotes = vec![
        memory_quote("5d02a8c4b1e9", 3, "run cargo fmt first", "acme/api"),
        memory_quote("a6f31c9e7d40", 5, "you forgot to format again", "acme/api"),
    ];
    Rules {
        kept: vec![first, second, third, fourth],
        waiting: vec![waiting_first, waiting_second, waiting_third],
        retired: vec![
            retired_rule(
                "01SAMPLEMEMORY0000000008",
                "Pin Node to 20",
                "Use Node 20 for this repository.",
                &[web],
                2,
                Retirement::Undone,
            ),
            retired_rule(
                "01SAMPLEMEMORY0000000009",
                "Prefer small commits",
                "Make small commits.",
                &[],
                5,
                Retirement::Dismissed,
            ),
            retired_rule(
                "01SAMPLEMEMORY0000000010",
                "Skip the linter on docs",
                "Do not run the linter when only docs changed.",
                &[api],
                9,
                Retirement::Dismissed,
            ),
        ],
    }
}

pub fn memory(s: &mut State, phase: Option<Phase>, pick: Option<&str>) {
    let mut o = overview(|_| {});
    o.rules = memory_rules();
    show(s, o);
    s.section = Section::Memory;
    s.memory.phase = phase;
    s.memory.selected = pick.map(str::to_owned);
}

pub fn memory_repository(s: &mut State) {
    let mut o = overview(|_| {});
    o.rules = memory_rules();
    let api = "github.com/acme/api";
    for r in o.rules.kept.iter_mut().take(2) {
        let key = r.places.first().cloned().unwrap_or_else(|| api.to_owned());
        r.reach = Reach::Repository(key);
    }
    show(s, o);
    s.section = Section::Memory;
    s.memory.phase = Some(Phase::InUse);
    s.memory.selected = Some("01SAMPLEMEMORY0000000001".to_owned());
}

fn two_workspaces() -> Overview {
    let cov = coverage_of(SAMPLE_PERCENT_ELIGIBLE, SAMPLE_COVERED);
    let scopes = std::collections::HashMap::new();
    let two = [
        workspace("acme", true, FolderState::Ready),
        workspace("beta", false, FolderState::Ready),
    ];
    let mut inputs = Inputs::new(sample_now(), &cov, &scopes);
    inputs.workspaces = &two;
    let mut o = inputs.build();
    o.repositories = vec![
        repository("api", "github.com/acme/api", 23, 21),
        repository("web", "github.com/beta/web", 14, 14),
    ];
    o.repositories_seen = o.repositories.len();
    o.hooks = Hooks {
        with_hook: 2,
        found: 2,
        missing: 0,
        tone: Tone::Ok,
    };
    let mut rules = memory_rules();
    rules.kept.truncate(3);
    rules.kept[0].reach = Reach::Workspace("acme".to_owned());
    rules.kept[1].reach = Reach::Workspace("acme".to_owned());
    rules.kept[2].reach = Reach::Workspace("beta".to_owned());
    o.rules = rules;
    o
}

pub fn home_workspaces(s: &mut State) {
    show(s, two_workspaces());
    s.home_view.tab = Some(crate::home::Tab::Workspaces);
}

pub fn home_no_workspace(s: &mut State) {
    let mut o = overview(|i| i.workspaces = &[]);
    o.rules = Rules::default();
    show(s, o);
    s.home_view.tab = Some(crate::home::Tab::Workspaces);
}

pub fn settings_workspaces(s: &mut State, rows: Vec<WorkspaceRow>) {
    show(s, overview(|i| i.workspaces = &[]));
    s.section = Section::Settings;
    s.pane = crate::settings_view::Pane::Advanced;
    let settings = crate::settings::SettingsData {
        home: "~/.cyber".to_owned(),
        config_exists: true,
        config_path: "/Users/sample/.cyber/config.toml".into(),
        workspaces: rows,
        ..Default::default()
    };
    if let Some(h) = s.home_data_mut() {
        h.settings = Ok(settings);
    }
}

pub fn settings_two_workspaces(s: &mut State) {
    settings_workspaces(
        s,
        vec![
            workspace("acme", true, FolderState::Ready),
            workspace("beta", false, FolderState::Ready),
            WorkspaceRow {
                name: "archive".to_owned(),
                path: "/Volumes/Archive/archive".into(),
                id: None,
                from_key: false,
                state: FolderState::Missing,
            },
        ],
    );
}

pub fn memory_empty(s: &mut State) {
    let mut o = overview(|_| {});
    o.rules = Rules::default();
    show(s, o);
    s.section = Section::Memory;
}

pub fn rules(s: &mut State) {
    let mut o = overview(|_| {});
    o.rules.waiting = waiting_rules();
    show(s, o);
    actions::sample_rules(s);
}

pub fn rules_empty(s: &mut State) {
    let mut o = overview(|_| {});
    o.rules.waiting = Vec::new();
    show(s, o);
    actions::sample_rules(s);
}

pub fn rules_toast(s: &mut State) {
    let mut o = overview(|_| {});
    o.rules.waiting = waiting_rules();
    o.rules.waiting.remove(1);
    show(s, o);
    actions::sample_rules(s);
    s.toast(
        crate::ui::toast::Toast::undo("Rule dismissed", crate::ui::toast::Undo::now(|_| {}))
            .detail("Check the simulator count before booting one"),
    );
}

fn welcome_detected() -> crate::onboard::Detected {
    let line = serde_json::json!({
        "event": "detect",
        "agents": [
            {
                "tool": "claude-code",
                "sessions": 612,
                "oldest": "2026-06-14T09:00:00Z",
                "newest": "2026-12-09T08:40:00Z",
                "dirs": [
                    {"path": "/Users/sample/.claude/projects", "display": "~/.claude/projects", "profile": "default", "files": 412, "protected": false},
                    {"path": "/Users/sample/.claude-work/projects", "display": "~/.claude-work/projects", "profile": "work", "files": 200, "protected": false}
                ]
            },
            {
                "tool": "codex",
                "sessions": 188,
                "oldest": "2026-08-02T09:00:00Z",
                "newest": "2026-12-08T17:10:00Z",
                "dirs": [
                    {"path": "/Users/sample/.codex/sessions", "display": "~/.codex/sessions", "profile": "default", "files": 188, "protected": false}
                ]
            },
            {
                "tool": "cursor",
                "sessions": 64,
                "oldest": "2026-10-01T09:00:00Z",
                "newest": "2026-12-05T12:00:00Z",
                "dirs": [
                    {"path": "/Users/sample/Library/Application Support/Cursor", "display": "~/Library/Application Support/Cursor", "profile": "default", "files": 64, "protected": true}
                ]
            }
        ],
        "looked_in": []
    })
    .to_string();
    crate::onboard::Detected::parse(&line).expect("the sample detect line parses")
}

fn welcome_engine() -> crate::welcome::Engine {
    crate::welcome::Engine {
        path: std::path::PathBuf::from("/Users/sample/.local/bin/cyber"),
        version: Some("1.0.0".to_owned()),
    }
}

fn feed(reading: &mut crate::onboard::Reading, lines: &[serde_json::Value]) {
    for line in lines {
        reading.apply(&line.to_string());
    }
}

fn quote(id: u64, text: &str, count: u64, agents: &[&str]) -> serde_json::Value {
    serde_json::json!({
        "event": "repeated",
        "id": id,
        "quote": text,
        "count": count,
        "last": "2026-12-08T10:00:00Z",
        "agents": agents,
    })
}

fn welcome_at(step: crate::welcome::Step) -> crate::welcome::Welcome {
    let mut w = crate::welcome::Welcome::at(step);
    w.arrived = true;
    w.engine = Some(welcome_engine());
    w
}

fn sample_home(s: &mut State) {
    s.dirs.user_home = Some(std::path::PathBuf::from("/Users/sample"));
}

fn open_welcome(s: &mut State, w: crate::welcome::Welcome) {
    s.person = Person::present();
    s.welcome = crate::welcome::Slot::Open(Box::new(w));
}

pub fn welcome_hello(s: &mut State) {
    let mut w = welcome_at(crate::welcome::Step::Hello);
    w.name = w.name.clone().seek(0, 0.34);
    s.window_key = false;
    open_welcome(s, w);
}

pub fn welcome_hello_rule(s: &mut State) {
    welcome_hello(s);
    if let crate::welcome::Slot::Open(w) = &mut s.welcome {
        w.hello_tab = crate::welcome::HelloTab::Rule;
    }
}

pub fn welcome_engine_checking(s: &mut State) {
    let mut w = welcome_at(crate::welcome::Step::Install);
    w.engine = Some(crate::welcome::Engine {
        path: std::path::PathBuf::from("/Users/sample/.local/bin/cyber"),
        version: None,
    });
    w.engine_run = Some(0);
    open_welcome(s, w);
}

pub fn welcome_arriving(s: &mut State) {
    let mut w = welcome_at(crate::welcome::Step::Hello);
    w.frozen = Some(0.45);
    s.window_key = false;
    open_welcome(s, w);
}

fn carrying_the_engine(s: &mut State, w: &mut crate::welcome::Welcome) {
    s.dirs.user_home = Some(std::path::PathBuf::from("/Users/sample"));
    w.bundle = Some(std::path::PathBuf::from(
        "/Applications/Cyber.app/Contents/Helpers/cyber",
    ));
    w.bundled_version = Some("cyber 1.1.0".to_owned());
    w.target = Some(std::path::PathBuf::from("/Users/sample/.local/bin/cyber"));
    w.path_on_shell = false;
}

fn welcome_add(s: &mut State) -> crate::welcome::Welcome {
    let mut w = welcome_at(crate::welcome::Step::Install);
    w.engine = None;
    carrying_the_engine(s, &mut w);
    w
}

pub fn welcome_install(s: &mut State) {
    let w = welcome_add(s);
    open_welcome(s, w);
}

pub fn welcome_install_brew(s: &mut State) {
    let mut w = welcome_at(crate::welcome::Step::Install);
    carrying_the_engine(s, &mut w);
    w.engine = Some(crate::welcome::Engine {
        path: std::path::PathBuf::from("/opt/homebrew/bin/cyber"),
        version: Some("cyber 1.0.1".to_owned()),
    });
    w.check = crate::welcome::Check::TooOld;
    open_welcome(s, w);
}

pub fn welcome_install_translocated(s: &mut State) {
    let mut w = welcome_add(s);
    w.moved = true;
    open_welcome(s, w);
}

pub fn welcome_engine_old(s: &mut State) {
    let mut w = welcome_at(crate::welcome::Step::Install);
    w.engine = Some(crate::welcome::Engine {
        path: std::path::PathBuf::from("/Users/sample/.local/bin/cyber"),
        version: Some("cyber 0.9.2".to_owned()),
    });
    w.check = crate::welcome::Check::TooOld;
    open_welcome(s, w);
}

pub fn welcome_engine_broken(s: &mut State) {
    let mut w = welcome_at(crate::welcome::Step::Install);
    w.engine = Some(crate::welcome::Engine {
        path: std::path::PathBuf::from("/Users/sample/.local/bin/cyber"),
        version: None,
    });
    w.check = crate::welcome::Check::Broken(
        "Cyber can't read its setup record.\nonboard-state.json: expected value at line 1 column 1\nThe file is in your Cyber home; move it aside and press Try again.".to_owned(),
    );
    w.details_open = true;
    open_welcome(s, w);
}

pub fn welcome_detect(s: &mut State) {
    let mut w = welcome_at(crate::welcome::Step::Detect);
    let detected = welcome_detected();
    w.ticks = vec![true; detected.folders().len()];
    if let Some(last) = w.ticks.last_mut() {
        *last = false;
    }
    w.detect = crate::welcome::Probe::Ready(detected);
    w.read = crate::welcome::ReadState::Running;
    open_welcome(s, w);
}

pub fn welcome_detect_none(s: &mut State) {
    let mut w = welcome_at(crate::welcome::Step::Detect);
    w.detect = crate::welcome::Probe::Ready(crate::onboard::Detected {
        agents: Vec::new(),
        looked_in: vec![
            "~/.claude/projects".to_owned(),
            "~/.codex/sessions".to_owned(),
            "~/.cursor".to_owned(),
        ],
    });
    open_welcome(s, w);
}

pub fn welcome_counting(s: &mut State) {
    let mut w = welcome_at(crate::welcome::Step::Index);
    let detected = welcome_detected();
    w.ticks = vec![true; detected.folders().len()];
    w.detect = crate::welcome::Probe::Ready(detected);
    w.read = crate::welcome::ReadState::Running;
    feed(
        &mut w.reading,
        &[
            serde_json::json!({"event": "count", "files_done": 420, "files_total": 864, "sessions": 402, "corrections": 187, "by_agent": {"claude-code": 98, "codex": 61, "cursor": 28}, "reached": "2026-11-02T09:00:00Z"}),
            quote(1, "use pnpm, not npm", 6, &["claude-code", "codex"]),
            quote(2, "don't mock the database in tests", 4, &["claude-code"]),
            quote(3, "keep the diff small", 3, &["codex"]),
        ],
    );
    open_welcome(s, w);
}

pub fn welcome_counting_repositories(s: &mut State) {
    welcome_counting(s);
    if let crate::welcome::Slot::Open(w) = &mut s.welcome {
        let line = serde_json::json!({"event": "count", "files_done": 420, "files_total": 864, "sessions": 402, "corrections": 187, "by_agent": {"claude-code": 98, "codex": 61, "cursor": 28}, "repositories": 11, "reached": "2026-11-02T09:00:00Z"});
        w.reading.apply(&line.to_string());
    }
}

pub fn welcome_ranked(s: &mut State) {
    let mut w = welcome_at(crate::welcome::Step::Index);
    let detected = welcome_detected();
    w.ticks = vec![true; detected.folders().len()];
    w.detect = crate::welcome::Probe::Ready(detected);
    w.confirmed = true;
    feed(
        &mut w.reading,
        &[
            serde_json::json!({"event": "count", "files_done": 864, "files_total": 864, "sessions": 864, "corrections": 412, "reached": "2026-06-14T09:00:00Z"}),
            serde_json::json!({"event": "confirmed", "excluded": 0, "sessions": 864, "corrections": 412}),
            serde_json::json!({
                "event": "thirty_days",
                "corrections": 143,
                "by_agent": {"claude-code": 71, "codex": 52, "cursor": 20},
                "top": [
                    quote(1, "use pnpm, not npm", 9, &["claude-code", "codex"]),
                    quote(2, "don't mock the database in tests", 7, &["claude-code"]),
                    quote(3, "keep the diff small", 5, &["codex", "cursor"]),
                ],
            }),
            serde_json::json!({"event": "end", "outcome": "committed", "files_done": 864, "sessions": 864, "corrections": 412, "excluded": 0}),
        ],
    );
    w.estimate = Some(crate::onboard::Estimate {
        calls: 4,
        command: "claude -p".to_owned(),
        commands: crate::onboard::Commands::default(),
        model_found: true,
        looked_for: vec!["claude".to_owned()],
        groups: Vec::new(),
    });
    w.estimate_asked = true;
    open_welcome(s, w);
}

pub fn welcome_ranked_removed(s: &mut State) {
    welcome_ranked(s);
    if let crate::welcome::Slot::Open(w) = &mut s.welcome {
        let line = serde_json::json!({"event": "count", "files_done": 864, "files_total": 864, "sessions": 864, "corrections": 412, "removed": {"provider": 3, "email": 1, "github": 1}, "reached": "2026-06-14T09:00:00Z"});
        w.reading.apply(&line.to_string());
    }
}

fn sample_estimate() -> crate::onboard::Estimate {
    let line = serde_json::json!({
        "event": "estimate",
        "calls": 4,
        "command": ["claude", "-p", "--no-session-persistence"],
        "commands": {
            "draft": ["claude", "-p", "--no-session-persistence"],
            "review": ["claude", "-p", "--model", "haiku", "--no-session-persistence"]
        },
        "model": {"found": true, "looked_for": ["claude"]},
        "unmatched": 0,
        "groups": [
            {"id": 0, "quote": "use pnpm, not npm", "sessions": 9, "last": "2026-12-10T09:00:00Z",
             "evidence": {
                "n": 1, "kind": "correction", "sessions": 9, "profiles": ["default", "work"],
                "evidence": [
                    {"action": "agent: ran npm install", "quote": "no, use pnpm here, never npm", "profile": "default", "project": "web"},
                    {"action": "agent: ran npm test", "quote": "pnpm, not npm", "profile": "work", "project": null},
                    {"action": "agent: edited package.json", "quote": "we use pnpm in every repo", "profile": "default", "project": "api"}
                ],
                "notes": [{"path": "~/.claude/CLAUDE.md", "headings": ["Tooling", "Style"]}]
             }},
            {"id": 1, "quote": "don't mock the database in tests", "sessions": 7, "last": "2026-12-09T09:00:00Z",
             "evidence": {
                "n": 2, "kind": "correction", "sessions": 7, "profiles": ["default"],
                "evidence": [
                    {"action": "agent: wrote a mock for the store", "quote": "don't mock the database in tests", "profile": "default", "project": "api"}
                ],
                "notes": [],
                "reverses": "Mock slow dependencies in tests."
             }},
            {"id": 2, "quote": "keep the diff small", "sessions": 5, "last": "2026-12-08T09:00:00Z",
             "evidence": {
                "n": 3, "kind": "correction", "sessions": 5, "profiles": ["default"],
                "evidence": [
                    {"action": "agent: changed 14 files", "quote": "keep the diff small, I can't review this", "profile": "default", "project": null}
                ],
                "notes": []
             }}
        ]
    });
    crate::onboard::Estimate::parse(&line.to_string()).expect("the sample estimate parses")
}

pub fn welcome_draft_start(s: &mut State) {
    let mut w = welcome_at(crate::welcome::Step::Draft);
    w.estimate = Some(sample_estimate());
    w.estimate_asked = true;
    w.draft_offered = true;
    open_welcome(s, w);
}

pub fn welcome_draft_start_all(s: &mut State) {
    welcome_draft_start(s);
    if let crate::welcome::Slot::Open(w) = &mut s.welcome {
        w.draft_all = true;
    }
}

pub fn welcome_draft(s: &mut State) {
    let mut w = welcome_at(crate::welcome::Step::Draft);
    let estimate = sample_estimate();
    let lines = [
        serde_json::json!({"event": "drafted", "group": 0, "title": "Use pnpm", "rule": "Use pnpm, never npm, in every repository.", "scope": "machine"}),
        serde_json::json!({"event": "verdict", "group": 0, "lesson": "01A", "confirmed": true, "reason": "the same correction in nine sessions"}),
        serde_json::json!({"event": "drafted", "group": 1, "title": "Real database in tests", "rule": "Run tests against a real database, not a mock.", "scope": "machine"}),
        serde_json::json!({"event": "verdict", "group": 1, "lesson": "01B", "confirmed": false, "reason": "one repository's habit, not a general rule"}),
    ];
    for line in lines {
        w.drafting.apply(&line.to_string(), &estimate.groups);
    }
    w.estimate = Some(estimate);
    w.draft_run = Some(1);
    w.draft_offered = true;
    w.draft_started = true;
    open_welcome(s, w);
}

pub fn welcome_draft_sent(s: &mut State) {
    welcome_draft(s);
    if let crate::welcome::Slot::Open(w) = &mut s.welcome {
        w.sent_tab = true;
    }
}

fn sample_waiting() -> Vec<crate::onboard::Waiting> {
    let line = serde_json::json!({
        "event": "queue",
        "waiting": [
            {"id": "R1", "title": "Use pnpm", "rule": "Use pnpm, never npm, in every repository.", "scope": "machine", "sessions": 9,
             "reviewer": "the same correction in nine sessions",
             "evidence": [
                {"quote": "no, use pnpm here, never npm", "at": "2026-12-08T10:00:00Z", "profile": "default", "project": null, "session": "a", "ordinal": 2, "action": "x"},
                {"quote": "pnpm, not npm", "at": "2026-12-03T10:00:00Z", "profile": "work", "project": null, "session": "b", "ordinal": 2, "action": "x"}
             ]},
            {"id": "R2", "title": "Small diffs", "rule": "Keep every diff small and say what you left out.", "scope": "machine", "sessions": 5, "reviewer": null,
             "evidence": [
                {"quote": "keep the diff small, I can't review this", "at": "2026-12-09T10:00:00Z", "profile": "default", "project": null, "session": "c", "ordinal": 4, "action": "x"},
                {"quote": "too much in one change, split it", "at": "2026-12-05T10:00:00Z", "profile": "work", "project": null, "session": "d", "ordinal": 3, "action": "x"}
             ]},
            {"id": "R3", "title": "No mocks", "rule": "Do not mock the database in tests.", "scope": "machine", "sessions": 7, "reviewer": null, "evidence": []}
        ]
    });
    crate::onboard::queue(&line.to_string()).expect("the sample queue parses")
}

const SAMPLE_BUDGET: u64 = 2_000;

fn sample_block(rules: &[&str]) -> String {
    let mut text = "rules (kept from your corrections; follow them):\n".to_owned();
    for rule in rules {
        text.push_str(&format!("- {rule}\n"));
    }
    text
}

fn sized(w: &mut crate::welcome::Welcome, kept: &[&str], with: Option<&str>) {
    let bytes = sample_block(kept).len() as u64;
    w.keep.size.kept = Some(if kept.is_empty() { 0 } else { bytes });
    w.keep.size.budget = Some(SAMPLE_BUDGET);
    w.keep.size.with_current = with.map(|rule| {
        let mut all = kept.to_vec();
        all.push(rule);
        sample_block(&all).len() as u64
    });
    w.start_block = (!kept.is_empty()).then(|| sample_block(kept));
}

fn decided_kept(waiting: &[crate::onboard::Waiting], ids: &[&str]) -> Vec<crate::welcome::Decided> {
    ids.iter()
        .map(|id| {
            let r = waiting.iter().find(|r| r.id == *id).expect("a sample rule");
            crate::welcome::Decided {
                id: r.id.clone(),
                title: r.title.clone(),
                rule: r.rule.clone(),
                verdict: crate::welcome::Verdict::Kept,
            }
        })
        .collect()
}

pub fn welcome_keep(s: &mut State) {
    let mut w = welcome_at(crate::welcome::Step::Keep);
    let waiting = sample_waiting();
    w.keep.total = waiting.len();
    w.keep.kept = 1;
    w.keep.decided = decided_kept(&waiting, &["R1"]);
    let next = waiting[1].rule.clone();
    w.keep.waiting = Some(waiting.into_iter().skip(1).collect());
    sized(
        &mut w,
        &["Use pnpm, never npm, in every repository."],
        Some(&next),
    );
    open_welcome(s, w);
}

pub fn welcome_keep_second(s: &mut State) {
    let mut w = welcome_at(crate::welcome::Step::Keep);
    let waiting = sample_waiting();
    w.keep.total = waiting.len();
    let second = waiting[1].rule.clone();
    w.keep.waiting = Some(waiting);
    w.keep.at = 1;
    sized(&mut w, &[], Some(&second));
    open_welcome(s, w);
}

pub fn welcome_done(s: &mut State) {
    let mut w = welcome_at(crate::welcome::Step::Done);
    w.keep.kept = 2;
    w.delivered = Some(crate::onboard::Delivered {
        agents: vec!["claude-code".to_owned(), "codex".to_owned()],
        chosen: vec!["claude-code".to_owned(), "codex".to_owned()],
        written: vec!["/Users/sample/.claude/settings.json".to_owned()],
        removed: Vec::new(),
    });
    w.scheduled = Some("03:30".to_owned());
    open_welcome(s, w);
}

pub fn welcome_keep_already_in(s: &mut State) {
    let mut w = welcome_at(crate::welcome::Step::Keep);
    let mut waiting = sample_waiting();
    waiting[0].already_in = vec!["CLAUDE.md".to_owned()];
    w.keep.total = waiting.len();
    let first = waiting[0].rule.clone();
    w.keep.waiting = Some(waiting);
    sized(&mut w, &[], Some(&first));
    open_welcome(s, w);
}

pub fn welcome_keep_rest(s: &mut State) {
    use crate::welcome::{KeepRest, Rest};
    let mut w = welcome_at(crate::welcome::Step::Keep);
    let waiting = sample_waiting();
    w.keep.total = waiting.len();
    let first = waiting[0].rule.clone();
    w.keep.rest = Some(KeepRest {
        titles: waiting
            .iter()
            .map(|r| (r.id.clone(), r.title.clone()))
            .collect(),
        phase: Rest::Asking,
    });
    w.keep.waiting = Some(waiting);
    sized(&mut w, &[], Some(&first));
    open_welcome(s, w);
}

pub fn welcome_keep_stopped(s: &mut State) {
    use crate::welcome::{KeepRest, Rest};
    let mut w = welcome_at(crate::welcome::Step::Keep);
    let waiting = sample_waiting();
    w.keep.total = waiting.len();
    w.keep.kept = 2;
    w.keep.decided = decided_kept(&waiting, &["R1", "R2"]);
    w.keep.rest = Some(KeepRest {
        titles: waiting
            .iter()
            .map(|r| (r.id.clone(), r.title.clone()))
            .collect(),
        phase: Rest::Stopped("the note is being written by another Cyber.".to_owned()),
    });
    let last = waiting[2].rule.clone();
    w.keep.waiting = Some(waiting.into_iter().skip(2).collect());
    sized(
        &mut w,
        &[
            "Use pnpm, never npm, in every repository.",
            "Keep every diff small and say what you left out.",
        ],
        Some(&last),
    );
    open_welcome(s, w);
}

fn sample_entries(rules_only: bool) -> String {
    let bin = "/Users/sample/.local/bin/cyber hook";
    let entry = |event: &str, tail: &str| serde_json::json!({event: [{"hooks": [{"type": "command", "command": format!("{bin} {tail}")}]}]});
    let mut hooks = serde_json::Map::new();
    let parts: &[(&str, &str)] = if rules_only {
        &[("SessionStart", "session-start --rules-only")]
    } else {
        &[
            ("SessionEnd", "session-end"),
            ("SessionStart", "session-start"),
            ("UserPromptSubmit", "prompt"),
        ]
    };
    for (event, tail) in parts {
        if let Some(entries) = entry(event, tail).as_object() {
            hooks.extend(entries.clone());
        }
    }
    serde_json::to_string_pretty(&serde_json::json!({ "hooks": hooks }))
        .expect("the sample entries print")
}

fn sample_plan() -> Vec<crate::onboard::AgentPlan> {
    let line = serde_json::json!({
        "event": "plan",
        "agents": [
            {"agent": "claude-code", "default": true, "sessions": 640, "removes": [],
             "files": [
                {"change": "write", "file": "/Users/sample/.claude/settings.json", "profile": "default",
                 "lines": sample_entries(false), "removes": null},
                {"change": "replace", "file": "/Users/sample/.claude-work/settings.json", "profile": "work",
                 "lines": sample_entries(false), "removes": sample_entries(true)}
             ]},
            {"agent": "codex", "default": false, "sessions": 224, "removes": [],
             "files": [{"change": "write", "file": "/Users/sample/.codex/hooks.json", "profile": null,
                        "lines": sample_entries(false), "removes": null}]}
        ]
    });
    crate::onboard::plan(&line.to_string()).expect("the sample plan parses")
}

pub fn welcome_deliver(s: &mut State) {
    let mut w = welcome_at(crate::welcome::Step::Deliver);
    let plan = sample_plan();
    w.agent_ticks = plan.iter().map(|a| a.default).collect();
    w.plan = crate::welcome::PlanState::Ready(plan);
    w.start_block = Some(
        "rules (kept from your corrections; follow them):\n- Use pnpm, never npm, in every repository.\n- Do not mock the database in tests.\n"
            .to_owned(),
    );
    sample_home(s);
    open_welcome(s, w);
}

pub fn welcome_schedule(s: &mut State) {
    let mut w = welcome_at(crate::welcome::Step::Schedule);
    w.details_open = true;
    open_welcome(s, w);
}

pub fn welcome_detect_done(s: &mut State) {
    let mut w = welcome_at(crate::welcome::Step::Detect);
    let detected = welcome_detected();
    w.ticks = vec![true; detected.folders().len()];
    w.detect = crate::welcome::Probe::Ready(detected);
    w.confirmed = true;
    w.revisit = true;
    w.left_out = vec!["/Users/sample/.claude-work/projects".to_owned()];
    open_welcome(s, w);
}

pub fn welcome_keep_done(s: &mut State) {
    use crate::welcome::{Decided, Verdict};
    let mut w = welcome_at(crate::welcome::Step::Keep);
    let waiting = sample_waiting();
    let decided = |id: &str, verdict| {
        let r = waiting.iter().find(|r| r.id == id).expect("a sample rule");
        Decided {
            id: r.id.clone(),
            title: r.title.clone(),
            rule: r.rule.clone(),
            verdict,
        }
    };
    w.keep.decided = vec![
        decided("R1", Verdict::Kept),
        decided("R2", Verdict::Dismissed),
        decided("R3", Verdict::Kept),
    ];
    w.keep.total = 3;
    w.keep.kept = 2;
    w.keep.dismissed = 1;
    w.keep.waiting = Some(Vec::new());
    w.revisit = true;
    w.start_block = Some(
        "rules (kept from your corrections; follow them):\n- Use pnpm, never npm, in every repository.\n- Do not mock the database in tests.\n"
            .to_owned(),
    );
    open_welcome(s, w);
}

pub fn welcome_deliver_done(s: &mut State) {
    let mut w = welcome_at(crate::welcome::Step::Deliver);
    let plan = sample_plan();
    w.agent_ticks = plan.iter().map(|a| a.default).collect();
    w.plan = crate::welcome::PlanState::Ready(plan);
    w.revisit = true;
    w.delivered = Some(crate::onboard::Delivered {
        agents: vec!["claude-code".to_owned()],
        chosen: vec!["Claude Code".to_owned()],
        written: vec![
            "/Users/sample/.claude/settings.json".to_owned(),
            "/Users/sample/.claude-work/settings.json".to_owned(),
        ],
        removed: Vec::new(),
    });
    w.start_block = Some(
        "rules (kept from your corrections; follow them):\n- Use pnpm, never npm, in every repository.\n- Do not mock the database in tests.\n"
            .to_owned(),
    );
    sample_home(s);
    open_welcome(s, w);
}

pub fn welcome_deliver_seen(s: &mut State) {
    welcome_deliver_done(s);
    if let crate::welcome::Slot::Open(w) = &mut s.welcome {
        w.seen = vec![crate::onboard::Seen {
            agent: "claude-code".to_owned(),
            profile: Some("default".to_owned()),
            at: time::OffsetDateTime::now_utc(),
            rules: 2,
        }];
    }
}

pub fn welcome_schedule_done(s: &mut State) {
    let mut w = welcome_at(crate::welcome::Step::Schedule);
    w.scheduled = Some("03:30".to_owned());
    w.details_open = true;
    open_welcome(s, w);
}

fn sample_lesson(n: u32, status: &str, at: OffsetDateTime, extra: serde_json::Value) -> Lesson {
    let stamp = at.format(&Rfc3339).unwrap_or_default();
    let mut record = serde_json::json!({
        "id": format!("01JACT00000000000000000{n:03}"),
        "kind": "correction",
        "key": format!("sample-{n}"),
        "title": "",
        "rule": "",
        "evidence": [],
        "seen": {"sessions": 3, "profiles": [], "first": stamp, "last": stamp},
        "status": status,
        "created": stamp,
        "updated": stamp,
    });
    for (key, value) in extra.as_object().cloned().unwrap_or_default() {
        record[key] = value;
    }
    serde_json::from_value(record).expect("a sample lesson")
}

fn sample_kept(by: &str, at: OffsetDateTime) -> serde_json::Value {
    serde_json::json!({"receipt": "01JACT00000000000000000999", "at": at.format(&Rfc3339).unwrap_or_default(), "edited": false, "by": by})
}

fn sample_changes() -> Vec<Lesson> {
    let now = sample_now();
    let named = |title: &str, rule: &str, extra: serde_json::Value| {
        let mut record = serde_json::json!({"title": title, "rule": rule});
        for (key, value) in extra.as_object().cloned().unwrap_or_default() {
            record[key] = value;
        }
        record
    };
    vec![
        sample_lesson(
            1,
            "kept",
            now - Duration::hours(1),
            named(
                "Run the formatter before committing",
                "Run cargo fmt before every commit.",
                serde_json::json!({"kept": sample_kept("person", now - Duration::hours(1))}),
            ),
        ),
        sample_lesson(
            2,
            "kept",
            now - Duration::hours(2),
            named(
                "Name the branch before the first push",
                "Create the branch with its final name first.",
                serde_json::json!({
                    "origin": "remember",
                    "kept": sample_kept("agent", now - Duration::hours(2)),
                }),
            ),
        ),
        sample_lesson(
            3,
            "kept",
            now - Duration::hours(30),
            named(
                "Check the simulator count before booting one",
                "Two simulators is the limit; list the booted ones first.",
                serde_json::json!({"kept": sample_kept("auto", now - Duration::hours(30))}),
            ),
        ),
        sample_lesson(
            4,
            "dismissed",
            now - Duration::days(2),
            named(
                "Seed the data after the migrations",
                "Seed the data after the migrations run.",
                serde_json::json!({"kept": sample_kept("person", now - Duration::days(3))}),
            ),
        ),
        sample_lesson(
            5,
            "dismissed",
            now - Duration::days(3),
            named(
                "Keep commit subjects short",
                "Keep commit subjects under 72 characters.",
                serde_json::json!({}),
            ),
        ),
        sample_lesson(
            6,
            "retired",
            now - Duration::days(4),
            named(
                "Use the staging database for previews",
                "Point previews at staging.",
                serde_json::json!({"retired_reason": "its source file was retired"}),
            ),
        ),
        sample_lesson(
            7,
            "rejected",
            now - Duration::days(5),
            named(
                "Deploy from the release branch",
                "Deploy with the release script.",
                serde_json::json!({"why": "names a command the repository doesn't have: release"}),
            ),
        ),
        sample_lesson(
            8,
            "dismissed",
            now - Duration::days(3),
            named(
                "Format before committing",
                "Format before committing.",
                serde_json::json!({"superseded_by": "01JACT00000000000000000001"}),
            ),
        ),
        sample_lesson(
            9,
            "pending",
            now - Duration::hours(5),
            named(
                "Deploy through the staging host",
                "Deploy through the staging host first.",
                serde_json::json!({
                    "origin": "remember",
                    "wait_reason": "names a host: deploy.example.com",
                }),
            ),
        ),
        sample_lesson(
            10,
            "pending",
            now - Duration::hours(9),
            named(
                "Check the load before a heavy build",
                "Check the load average before a heavy build.",
                serde_json::json!({}),
            ),
        ),
        sample_lesson(
            11,
            "pending",
            now - Duration::hours(9),
            named(
                "From an instruction file",
                "Always run the tests.",
                serde_json::json!({"source": "CLAUDE.md"}),
            ),
        ),
    ]
}

fn sample_health() -> Health {
    Health {
        at: sample_now() - Duration::hours(3),
        eligible: 214,
        covered: 200,
        rate: Some(200.0 / 214.0),
        below_target: true,
        ended: Ended::Finished,
    }
}

fn show_activity(s: &mut State, lessons: &[Lesson], health: Option<Health>) {
    let mut data = HomeData::of(overview(|_| {}));
    data.activity = Activity::build(lessons, health, sample_now());
    s.section = Section::Activity;
    s.paused = true;
    s.person = Person::present();
    s.read_at = Some(crate::shell::local_now());
    s.data = Loadable::Ready(data);
}

pub fn activity(s: &mut State, filter: Filter, who: Who) {
    show_activity(s, &sample_changes(), None);
    s.activity_view.filter = filter;
    s.activity_view.who = who;
}

pub fn activity_open(s: &mut State) {
    show_activity(s, &sample_changes(), None);
    let first = s.activity().and_then(|a| {
        crate::activity::days(&a.shown(s.activity_view.days), Filter::All, Who::Anyone)
            .first()
            .map(|d| d.date)
    });
    if let Some(day) = first {
        s.toggle_day(day);
    }
}

pub fn activity_health(s: &mut State) {
    show_activity(s, &sample_changes(), Some(sample_health()));
}

pub fn activity_empty(s: &mut State) {
    show_activity(s, &[], None);
}

pub fn activity_quiet(s: &mut State) {
    let settled: Vec<Lesson> = sample_changes()
        .into_iter()
        .filter(|l| l.status != cyber_core::lessons::Status::Pending)
        .collect();
    show_activity(s, &settled, None);
    s.data = match std::mem::replace(&mut s.data, Loadable::loading()) {
        Loadable::Ready(mut d) => {
            d.activity = Activity::build(&settled, None, sample_now() + Duration::days(20));
            Loadable::Ready(d)
        }
        other => other,
    };
}

pub fn activity_none(s: &mut State, filter: Filter) {
    let kept: Vec<Lesson> = sample_changes().into_iter().take(3).collect();
    show_activity(s, &kept, None);
    s.activity_view.filter = filter;
}
