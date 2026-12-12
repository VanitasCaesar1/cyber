use cyber_core::config::Config;
use cyber_core::coverage::{self, AgentRate, Coverage, Measure, Rate, Reason};
use cyber_core::hooks::AgentDirs;
use time::macros::datetime;
use time::{Duration, OffsetDateTime};

use crate::data::{self, HomeData, Hooks, Inputs, MissRow, Overview, Repository, RuleRow, Tone};
use crate::loadout_edit::Person;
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
        why: None,
        created: sample_now() - Duration::days(1),
        kept_at: None,
        receipt: None,
        updated: sample_now(),
    }
}

pub fn overview(configure: impl FnOnce(&mut Inputs)) -> Overview {
    let cov = coverage_of(SAMPLE_PERCENT_ELIGIBLE, SAMPLE_COVERED);
    let scopes = std::collections::HashMap::new();
    let mut inputs = Inputs::new(sample_now(), &cov, &scopes);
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
