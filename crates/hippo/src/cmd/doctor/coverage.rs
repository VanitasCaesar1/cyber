//! `hippo doctor --coverage [--days N] [--json]`: the coverage report
//! alone (`docs/designs/coverage.md`, "The coverage report"), as JSON or as
//! the plain text the design shows. Dates and times in the text are local.

use std::path::Path;

use hippo_core::config::Config;
use hippo_core::coverage::{self, Absent, Coverage, Measure, Rate};
use hippo_core::hooks::{self, AgentDirs};
use hippo_core::index::Index;
use hippo_core::usage::local_offset_at;
use time::format_description::FormatItem;
use time::macros::format_description;
use time::{Duration, OffsetDateTime};

const DAY: &[FormatItem<'static>] = format_description!("[day padding:none] [month repr:short]");
const DAY_TIME: &[FormatItem<'static>] =
    format_description!("[day padding:none] [month repr:short] [hour]:[minute]");
const MID_DOT: &str = " · ";

/// Runs the report over the last `days` days and prints it; whether it
/// reads below the target (the command then exits 1). With no rollup or
/// index to measure from it prints what `hippo doctor`'s row says, and
/// passes.
pub fn print(cfg: &Config, days: i64, json: bool) -> anyhow::Result<bool> {
    let dirs = AgentDirs::from_env();
    let index = Index::open(&cfg.home, false).ok();
    let now = OffsetDateTime::now_utc();
    let (cov, absent) =
        match coverage::measure(cfg, index.as_ref(), &dirs, Duration::days(days), now) {
            Measure::Measured(cov) => (cov, None),
            Measure::NotMeasured { why, coverage } => (coverage, Some(why)),
        };
    if json {
        println!("{}", serde_json::to_string_pretty(&cov)?);
    } else {
        print!("{}", text(&cov, absent, now, dirs.user_home.as_deref()));
    }
    Ok(cov.below_target())
}

fn day(t: OffsetDateTime) -> String {
    t.to_offset(local_offset_at(t))
        .format(DAY)
        .unwrap_or_default()
}

fn day_time(t: OffsetDateTime) -> String {
    t.to_offset(local_offset_at(t))
        .format(DAY_TIME)
        .unwrap_or_default()
}

/// `name 93% of 184`, or `name 0` with no session.
fn share(name: &str, rate: &Rate) -> String {
    match rate.percent() {
        Some(p) => format!("{name} {p}% of {}", rate.eligible),
        None => format!("{name} 0"),
    }
}

/// `name`, with the folder beside it when `clash` (another entry has the
/// same name).
fn named(name: &str, dir: Option<&Path>, clash: bool, home: Option<&Path>) -> String {
    match dir {
        Some(dir) if clash => format!("{name} ({})", hooks::shorten(dir, home)),
        _ => name.to_owned(),
    }
}

/// One line: `label` padded to the column, then `value`; none when `value`
/// is empty.
fn line(out: &mut String, label: &str, value: &str) {
    if !value.is_empty() {
        out.push_str(&format!("{label:<11}{value}\n"));
    }
}

/// The report as the plain text form, in the design's order. `absent` is
/// why nothing could be measured, when that is so.
fn text(
    cov: &Coverage,
    absent: Option<Absent>,
    now: OffsetDateTime,
    home: Option<&Path>,
) -> String {
    let mut out = String::new();
    let head = match (cov.window_start, cov.share().percent()) {
        _ if absent.is_some() => absent.map_or("", Absent::text).to_owned(),
        (None, _) => "not measured yet: no hook run or install is recorded".to_owned(),
        (Some(from), Some(p)) => format!(
            "{p}% of {} sessions, {} to {}",
            cov.eligible,
            day(from),
            day(now)
        ),
        (Some(from), None) => format!("no eligible sessions, {} to {}", day(from), day(now)),
    };
    line(&mut out, "coverage", &head);
    for gap in &cov.open {
        let ending = coverage::command_or_fix(gap.command.as_deref(), &gap.fix);
        line(&mut out, "open", &format!("{}    {ending}", gap.sentence));
    }
    let agents: Vec<String> = cov
        .by_agent
        .iter()
        .map(|a| share(&a.name, &a.rate))
        .collect();
    line(&mut out, "agent", &agents.join(MID_DOT));
    let profiles: Vec<String> = cov
        .by_profile
        .iter()
        .map(|p| {
            let clash = cov.by_profile.iter().filter(|o| o.name == p.name).count() > 1;
            share(&named(&p.name, p.dir.as_deref(), clash, home), &p.rate)
        })
        .collect();
    line(&mut out, "profile", &profiles.join(MID_DOT));
    let repositories: Vec<String> = cov
        .by_repository
        .iter()
        .map(|r| {
            let name = match &r.key {
                Some(key) if *key != r.name => {
                    format!("{} ({})", r.name, hooks::shorten(Path::new(key), home))
                }
                _ => r.name.clone(),
            };
            share(&name, &r.rate)
        })
        .collect();
    line(&mut out, "repository", &repositories.join(MID_DOT));
    let mut apart = Vec::new();
    if let Some(p) = cov.automated.percent() {
        apart.push(format!("{} sessions, {p}%", cov.automated.eligible));
    }
    if !cov.outside_target.is_empty() {
        let outside: Vec<String> = cov
            .outside_target
            .iter()
            .map(|o| match o.id_match {
                Some(m) => format!(
                    "{} {} (id match {}%)",
                    o.agent,
                    o.sessions,
                    // Floored, as every share is; the epsilon keeps 29 of 50
                    // from reading 57.99999999999999.
                    (m * 100.0 + 1e-6).floor()
                ),
                None => format!("{} {}", o.agent, o.sessions),
            })
            .collect();
        apart.push(format!("outside the target: {}", outside.join(MID_DOT)));
    }
    line(&mut out, "automated", &apart.join(MID_DOT));
    for u in &cov.unmatched_profiles {
        let what = match (u.hooked, u.indexed) {
            (true, _) => "hooked, no sessions read".to_owned(),
            (false, n) => format!("{n} sessions read, no hook"),
        };
        line(&mut out, "unmatched", &format!("{}: {what}", u.profile));
    }
    rows(&mut out, cov, home);
    for m in &cov.misses {
        let name = match &m.profile {
            Some(p) => format!("{} {p}", m.agent.as_str()),
            None => m.agent.as_str().to_owned(),
        };
        let detail = match (&m.why, &m.source) {
            (Some(why), Some(source)) => format!(" ({why}, on {source})"),
            (Some(why), None) => format!(" ({why})"),
            (None, Some(source)) => format!(" (on {source})"),
            (None, None) => String::new(),
        };
        line(
            &mut out,
            "missed",
            &format!(
                "{}  {name}  {}  {}  {}{detail}",
                day_time(m.started),
                m.client.as_deref().unwrap_or("-"),
                m.folder.as_deref().unwrap_or("-"),
                m.reason.name()
            ),
        );
    }
    if let Some(ms) = cov.p95_start_ms {
        line(&mut out, "p95", &format!("{ms} ms per start"));
    }
    if !cov.chips_ask_only.is_empty() {
        line(
            &mut out,
            "chips",
            &format!("by asking only: {}", cov.chips_ask_only.join(", ")),
        );
    }
    out
}

/// The `row` lines, their first three columns lined up.
fn rows(out: &mut String, cov: &Coverage, home: Option<&Path>) {
    let cells: Vec<[String; 4]> = cov
        .rows
        .iter()
        .map(|r| {
            let clash = cov
                .rows
                .iter()
                .filter(|o| o.agent == r.agent && o.profile == r.profile)
                .count()
                > 1;
            let who = match &r.profile {
                Some(p) => format!(
                    "{} {}",
                    r.agent.as_str(),
                    named(p, r.dir.as_deref(), clash, home)
                ),
                None => r.agent.as_str().to_owned(),
            };
            let state = r
                .state
                .map_or("unknown", crate::cmd::hooks::state_word)
                .to_owned();
            let since = r
                .on_at
                .map(|t| format!("since {}", day(t)))
                .unwrap_or_default();
            let counts = match (r.covered, r.eligible) {
                (Some(c), Some(e)) => {
                    let last = r
                        .last_covered
                        .map(|t| format!(", last {}", day_time(t)))
                        .unwrap_or_default();
                    format!("{c} of {e}{last}")
                }
                _ => String::new(),
            };
            [who, state, since, counts]
        })
        .collect();
    let width = |i: usize| {
        cells
            .iter()
            .map(|c| c[i].chars().count())
            .max()
            .unwrap_or(0)
    };
    let (w0, w1, w2) = (width(0), width(1), width(2));
    for c in &cells {
        let value = format!("{:<w0$}  {:<w1$}  {:<w2$}  {}", c[0], c[1], c[2], c[3]);
        line(out, "row", value.trim_end());
    }
}
