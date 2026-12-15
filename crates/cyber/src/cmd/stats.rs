use super::visible;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{bail, Context, Result};
use cyber_core::chips;
use cyber_core::config::{Config, Workspace};
use cyber_core::hook_log::{self, Event, HookRun};
use cyber_core::hooks::AgentDirs;
use cyber_core::index::Index;
use cyber_core::lessons::{detect, repeats};
use cyber_core::records::IngestState;
use cyber_core::rollup::{Found, Rollup};
use cyber_core::scorecard;
use cyber_core::{skill_loads, skills};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use time::{Date, Duration, OffsetDateTime};

#[derive(clap::Subcommand)]
pub enum Command {
    #[command(
        about = "Repeats of a rule you already gave, per 100 sessions you typed in, by week"
    )]
    Repeats {
        #[arg(help = "Weeks to show, ending with this one")]
        #[arg(long, default_value_t = 12, value_parser = clap::value_parser!(u32).range(1..=104))]
        weeks: u32,
        #[arg(help = "Print one JSON object")]
        #[arg(long)]
        json: bool,
        #[arg(
            help = "Draw this many repeats (1 to 1000) for you to label by hand, instead of the report"
        )]
        #[arg(long, value_name = "N", requires = "out", value_parser = clap::value_parser!(u32).range(1..=1000))]
        sample: Option<u32>,
        #[arg(
            help = "Seed of the draw; the same seed and groups give the same sample [default: 20261210]"
        )]
        #[arg(long, requires = "sample")]
        seed: Option<u64>,
        #[arg(help = "Where to write the sample; the key goes beside it as <name>.key.json")]
        #[arg(long, value_name = "PATH", requires = "sample")]
        out: Option<PathBuf>,
        #[arg(
            long,
            conflicts_with = "sample",
            help = "Print each rule you added with `cyber guard add`: its fires, asks and refusals since, from the guard's log, instead of the report"
        )]
        rules: bool,
    },
    #[command(
        about = "Rules agents sent through cyber remember in the last 14 days: kept, waiting, refused"
    )]
    Remember {
        #[arg(help = "Print one JSON object")]
        #[arg(long)]
        json: bool,
    },
    #[command(about = "Chips sessions had, and how they came: named, default, asked, restored")]
    Chips {
        #[arg(help = "Days to count, ending now")]
        #[arg(long, default_value_t = 7, value_parser = clap::value_parser!(u32).range(1..=91))]
        days: u32,
        #[arg(help = "Print one JSON object")]
        #[arg(long)]
        json: bool,
    },
    #[command(
        about = "Skills your sessions loaded, by loadout, each counted as started by the agent or by you; read from your agents' own transcripts, stored nowhere"
    )]
    Skills {
        #[arg(help = "Days to look back (1 to 365)")]
        #[arg(long, default_value_t = 30, value_parser = clap::value_parser!(u32).range(1..=365))]
        days: u32,
        #[arg(help = "Print one JSON object")]
        #[arg(long)]
        json: bool,
    },
    #[command(
        about = "The Scorecard's counts by arm and by chip, and whether there are enough sessions; never a ratio"
    )]
    Scorecard {
        #[arg(help = "First day to count, as YYYY-MM-DD [default: the first day with an arm]")]
        #[arg(long, value_name = "DATE")]
        since: Option<String>,
        #[arg(help = "Last day to count, as YYYY-MM-DD [default: now]")]
        #[arg(long, value_name = "DATE")]
        until: Option<String>,
        #[arg(
            help = "Instead, the outcome table over every eligible Claude Code and Codex session in a past range"
        )]
        #[arg(long)]
        baseline: bool,
        #[arg(help = "Print one JSON object")]
        #[arg(long)]
        json: bool,
    },
}

pub fn run(command: Command) -> Result<ExitCode> {
    match command {
        Command::Repeats {
            weeks,
            json,
            sample: Some(n),
            seed,
            out: Some(out),
            ..
        } => sample_command(weeks, json, n, seed.unwrap_or(DEFAULT_SEED), &out),
        Command::Repeats {
            json, rules: true, ..
        } => rules_command(json),
        Command::Repeats { weeks, json, .. } => repeats_command(weeks, json),
        Command::Remember { json } => remember_command(json),
        Command::Chips { days, json } => chips_command(days, json),
        Command::Skills { days, json } => skills_command(days, json),
        Command::Scorecard {
            since,
            until,
            baseline,
            json,
        } => scorecard_command(since.as_deref(), until.as_deref(), baseline, json),
    }
}

const DAY: &[time::format_description::FormatItem<'static>] =
    time::macros::format_description!("[year]-[month]-[day]");

fn parse_day(text: &str, flag: &str) -> Result<Date> {
    Date::parse(text, DAY)
        .with_context(|| format!("{flag} wants a day like 2026-12-12, not {text}"))
}

fn scorecard_command(
    since: Option<&str>,
    until: Option<&str>,
    baseline: bool,
    json: bool,
) -> Result<ExitCode> {
    let cfg = Config::load()?;
    let now = OffsetDateTime::now_utc();
    let until = match until {
        Some(day) => parse_day(day, "--until")?.midnight().assume_utc() + Duration::days(1),
        None => now,
    };
    let since_day = since.map(|d| parse_day(d, "--since")).transpose()?;
    let all = hook_log::read(
        &cfg.home,
        OffsetDateTime::UNIX_EPOCH,
        &[Event::Prompt, Event::Topic, Event::Start],
    );
    let first_arm = scorecard::first_arm(&all);
    let holdout = cfg.remember.scorecard_holdout;

    if baseline {
        if let Some(open) = scorecard::open_window(holdout, first_arm, until) {
            eprintln!(
                "scorecard: --baseline can't read inside an open window (open since {open})."
            );
            return Ok(ExitCode::from(1));
        }
    }
    let since = match since_day {
        Some(day) => day.midnight().assume_utc(),
        None if baseline => until - Duration::days(49),
        None => first_arm.unwrap_or(now - Duration::days(7)),
    };
    if since >= until {
        bail!("--since must be before --until");
    }
    if !baseline && first_arm.is_none() && !holdout {
        let card = model(&cfg, &all, holdout, since, until, now)?;
        if json {
            println!("{}", serde_json::to_string_pretty(&card)?);
        } else {
            println!(
                "scorecard: the holdout is off; cyber config set scorecard_holdout on --yes starts it."
            );
            println!("default picks with no arm  {}", card.no_arm);
        }
        return Ok(ExitCode::SUCCESS);
    }
    if baseline {
        return baseline_command(&cfg, since, until, json);
    }
    let card = model(&cfg, &all, holdout, since, until, now)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&card)?);
        return Ok(ExitCode::SUCCESS);
    }
    print_scorecard(&card);
    Ok(ExitCode::SUCCESS)
}

fn open_rollup(cfg: &Config) -> Result<Rollup> {
    match Rollup::find_read_only(&cfg.home)? {
        Found::Ready(rollup) => Ok(rollup),
        Found::Missing | Found::OtherFormat => {
            bail!("no rollup to read yet; run cyber ingest first")
        }
    }
}

fn model(
    cfg: &Config,
    all: &[HookRun],
    holdout: bool,
    since: OffsetDateTime,
    until: OffsetDateTime,
    now: OffsetDateTime,
) -> Result<scorecard::Scorecard> {
    let runs: Vec<HookRun> = all
        .iter()
        .filter(|r| r.at >= since && r.at <= until)
        .cloned()
        .collect();
    let rollup = open_rollup(cfg)?;
    let index = Index::open_read_only(&cfg.home)?;
    let mut eligible = BTreeSet::new();
    let mut seen = BTreeSet::new();
    for run in &runs {
        if !seen.insert(run.session.as_str()) {
            continue;
        }
        if let Some(facts) = rollup.session(&run.session)? {
            if detect::eligible(&facts) {
                eligible.insert(run.session.clone());
            }
        }
    }
    let mut corrections: BTreeMap<String, u32> = BTreeMap::new();
    let (_, found) = detect::corrections(&index, &rollup, since)?;
    for (evidence, _) in found {
        if eligible.contains(&evidence.session) {
            *corrections.entry(evidence.session).or_default() += 1;
        }
    }
    let asked: BTreeSet<String> = index
        .chip_asks(since, until)?
        .into_iter()
        .map(|a| a.session)
        .collect();
    let last_ingest = IngestState::load(&cfg.home.join("ingest-state.json"))
        .ok()
        .map(|s| s.last_ingest);
    Ok(scorecard::compute(&scorecard::Inputs {
        holdout,
        since,
        until,
        now,
        last_ingest,
        runs: &runs,
        eligible: &eligible,
        corrections: &corrections,
        asked: &asked,
        counter: scorecard::Counter::current(),
    }))
}

fn print_scorecard(card: &scorecard::Scorecard) {
    println!("scorecard {} to {}", card.since.date(), card.until.date());
    println!(
        "holdout               {}",
        if card.holdout { "on" } else { "off" }
    );
    let chip = &card.arms.chip;
    let held = &card.arms.holdout;
    println!(
        "chip arm              {} sessions, {} compared, {} where the chip did not arrive",
        chip.sessions, chip.compared, chip.not_arrived
    );
    println!(
        "holdout arm           {} sessions, {} compared, crossovers: {} named, {} asked",
        held.sessions, held.compared, held.crossovers.named, held.crossovers.asked
    );
    println!("left out              {} (not eligible)", card.left_out);
    println!("no arm                {}", card.no_arm);
    println!("by chip               default chip arm, default holdout arm, named");
    for (name, row) in &card.by_chip {
        println!(
            "  {name:<30} {:>5} {:>5} {:>5}",
            row.chip, row.holdout, row.named
        );
    }
    let p = &card.pooled;
    println!("compared sessions     {}", p.sessions);
    match (p.mean, p.se) {
        (Some(mean), Some(se)) => println!(
            "pooled mean {mean:.3}, pooled SE {se:.4}, enough sessions: {}",
            if p.enough { "yes" } else { "no" }
        ),
        _ => println!("pooled SE             not computable yet"),
    }
    match p.needed_per_arm {
        Some(n) => println!("needed per arm        {n}"),
        None => println!("needed per arm        not computable yet"),
    }
    if card.pending_days.is_empty() {
        println!("pending ingest        none");
    } else {
        println!("pending ingest        {}", card.pending_days.join(", "));
    }
    let commit = card.counter.commit.as_deref().unwrap_or("unknown");
    println!(
        "counter               cyber {} ({commit})",
        card.counter.version
    );
}

fn baseline_command(
    cfg: &Config,
    since: OffsetDateTime,
    until: OffsetDateTime,
    json: bool,
) -> Result<ExitCode> {
    let rollup = open_rollup(cfg)?;
    let index = Index::open_read_only(&cfg.home)?;
    let mut counts: BTreeMap<String, u32> = rollup
        .sessions_in(since, until)?
        .into_iter()
        .filter(|r| {
            detect::eligible(&r.facts) && matches!(r.facts.tool.as_str(), "claude-code" | "codex")
        })
        .map(|r| (r.facts.id, 0))
        .collect();
    let (_, found) = detect::corrections(&index, &rollup, since)?;
    for (evidence, _) in found {
        if evidence.at < until {
            if let Some(n) = counts.get_mut(&evidence.session) {
                *n += 1;
            }
        }
    }
    let per: Vec<u32> = counts.into_values().collect();
    let table = scorecard::baseline(since, until, &per, scorecard::Counter::current());
    if json {
        println!("{}", serde_json::to_string_pretty(&table)?);
        return Ok(ExitCode::SUCCESS);
    }
    println!("baseline {} to {}", table.since.date(), table.until.date());
    println!("eligible sessions     {}", table.sessions);
    println!("corrections           {}", table.corrections);
    println!();
    println!("measure                                  mean  variance/mean  needed per arm");
    for m in &table.measures {
        let needed = m
            .needed_per_arm
            .map_or_else(|| "-".to_owned(), |n| n.to_string());
        println!(
            "{:<38} {:>6.3} {:>14.2} {:>15}",
            m.measure, m.mean, m.variance_over_mean, needed
        );
    }
    let commit = table.counter.commit.as_deref().unwrap_or("unknown");
    println!(
        "counter               cyber {} ({commit})",
        table.counter.version
    );
    Ok(ExitCode::SUCCESS)
}

fn skills_command(days: u32, json: bool) -> Result<ExitCode> {
    let cfg = Config::load()?;
    let dirs = AgentDirs::from_env();
    let folder = std::env::current_dir().unwrap_or_default();
    let installed = skills::installed_in(&dirs, &folder);
    let known: HashSet<String> = installed
        .codex
        .iter()
        .flat_map(|s| [s.folder.clone(), s.name.clone()])
        .collect();
    let found = skill_loads::read(&cfg, days, &known);
    if json {
        let loads: Vec<serde_json::Value> = found
            .loads
            .iter()
            .map(|l| {
                serde_json::json!({
                    "skill": l.skill,
                    "loadout": l.loadout,
                    "agent_loads": l.agent_loads,
                    "person_loads": l.person_loads,
                })
            })
            .collect();
        let report = serde_json::json!({
            "v": 1,
            "days": days,
            "loads": loads,
            "sessions_with_loadout": found.sessions_with_loadout,
            "sessions_without": found.sessions_without,
        });
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(ExitCode::SUCCESS);
    }
    println!("skills loaded over the last {days} days");
    println!("sessions with a loadout  {}", found.sessions_with_loadout);
    println!("sessions without         {}", found.sessions_without);
    if found.loads.is_empty() {
        println!("no skill was loaded in these sessions");
    }
    for l in &found.loads {
        println!(
            "  {:<30} {:<12} agent {:>4}  you {:>4}",
            visible(&l.skill),
            l.loadout
                .as_deref()
                .map_or("no loadout".to_owned(), visible),
            l.agent_loads,
            l.person_loads
        );
    }
    println!();
    println!("agent: the agent chose the skill; you: you typed it. Codex has no load marker of its own, so its counts are a floor.");
    Ok(ExitCode::SUCCESS)
}

fn remember_command(json: bool) -> Result<ExitCode> {
    let cfg = Config::load()?;
    let counts = cyber_core::lessons::remember::counts(&cfg.home, OffsetDateTime::now_utc());
    if json {
        println!(
            "{}",
            serde_json::json!({
                "days": cyber_core::lessons::remember::STATS_DAYS,
                "kept": counts.kept,
                "waiting": counts.waiting,
                "refused": counts.refused,
            })
        );
        return Ok(ExitCode::SUCCESS);
    }
    println!(
        "cyber remember over the last {} days",
        cyber_core::lessons::remember::STATS_DAYS
    );
    println!("kept     {}", counts.kept);
    println!("waiting  {}", counts.waiting);
    println!("refused  {}", counts.refused);
    if !cfg.remember.remember_keep {
        println!();
        println!("remember_keep is off, so every rule waits for you; `cyber config set remember_keep on` turns it on");
    }
    Ok(ExitCode::SUCCESS)
}

fn chips_command(days: u32, json: bool) -> Result<ExitCode> {
    let cfg = Config::load()?;
    let until = OffsetDateTime::now_utc();
    let since = until - Duration::days(i64::from(days));
    let index = Index::open_read_only(&cfg.home)?;
    let stats = chips::stats(&cfg.home, &index, since, until)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&stats)?);
        return Ok(ExitCode::SUCCESS);
    }
    println!(
        "chips over the last {days} days ({} to {})",
        stats.since.date(),
        stats.until.date()
    );
    println!("sessions with a chip  {}", stats.sessions_total);
    let mut each: Vec<(&String, &u32)> = stats.sessions.iter().collect();
    each.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    for (name, n) in each {
        println!("  {:<30} {n}", visible(name));
    }
    println!("loaded by asking      {}", stats.asked);
    println!("stacked               {}", stats.stacked);
    println!("re-asked              {}", stats.re_asked);
    println!("refused sessions      {}", stats.refused_sessions);
    println!("refused               {}", stats.refused);
    println!("over the cap          {}", stats.over_cap);
    println!("unreadable            {}", stats.unreadable);
    println!("no such chip          {}", stats.no_such_chip);
    if !chips::on(&cfg.home) {
        println!();
        println!("chips are off, so no new session gets one; `cyber chip on` turns them on");
    }
    Ok(ExitCode::SUCCESS)
}

const DEFAULT_SEED: u64 = 20_261_210;

fn key_path(out: &Path) -> PathBuf {
    let stem = out
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    out.with_file_name(format!("{stem}.key.json"))
}

fn in_git_work_tree(dir: &Path) -> bool {
    dir.ancestors()
        .any(|d| std::fs::symlink_metadata(d.join(".git")).is_ok())
}

fn destination(out: &Path, workspaces: &[PathBuf]) -> Result<(PathBuf, PathBuf)> {
    let Some(name) = out.file_name() else {
        bail!(
            "--out {} names no file; give a path like ~/cyber-audit/repeats.json",
            out.display()
        );
    };
    let parent = match out.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let parent = std::fs::canonicalize(parent).with_context(|| {
        format!(
            "the folder {} does not exist; cyber creates no folders for a sample, so make it first",
            parent.display()
        )
    })?;
    if !parent.is_dir() {
        bail!(
            "{} is not a folder; give --out a file in an existing folder",
            parent.display()
        );
    }
    if in_git_work_tree(&parent) {
        bail!(
            "{} is inside a git work tree. A sample holds your own words and must not be committed by accident; pick a folder outside every repository, such as ~/cyber-audit",
            parent.display()
        );
    }
    for ws in workspaces {
        let ws = std::fs::canonicalize(ws).unwrap_or_else(|_| ws.clone());
        if parent.starts_with(&ws) {
            bail!(
                "{} is inside your workspace ({}), whose notes are read and shared. A sample holds your own words; pick a folder outside it, such as ~/cyber-audit",
                parent.display(),
                ws.display()
            );
        }
    }
    let out = parent.join(name);
    let key = key_path(&out);
    for p in [&out, &key] {
        if std::fs::symlink_metadata(p).is_ok() {
            bail!(
                "{} already exists and cyber never replaces it; choose another --out, or move that file yourself if it is a sample you no longer need",
                p.display()
            );
        }
    }
    Ok((out, key))
}

fn sample_command(weeks: u32, json: bool, n: u32, seed: u64, out: &Path) -> Result<ExitCode> {
    let cfg = Config::load()?;
    let roots: Vec<PathBuf> = cfg
        .workspace_entries()
        .into_iter()
        .map(|e| e.path)
        .collect();
    let (out, key) = destination(out, &roots)?;
    let ws = match cfg.workspace {
        Some(_) => Workspace::load(&cfg).ok(),
        None => None,
    };
    let drawn = repeats::sample_from_home(
        &cfg,
        ws.as_ref(),
        weeks as usize,
        OffsetDateTime::now_utc(),
        seed,
        n as usize,
    )?;
    repeats::sample::write_files(&drawn, &out, &key)?;
    let header = &drawn.sample.header;
    if json {
        let summary = serde_json::json!({
            "total_in_window": header.total_in_window,
            "n": header.n,
            "seed": seed,
            "sample": out,
            "key": key,
        });
        println!("{}", serde_json::to_string_pretty(&summary)?);
        return Ok(ExitCode::SUCCESS);
    }
    println!("repeats in the window: {}", header.total_in_window);
    println!("sampled:               {}", header.n);
    println!("seed:                  {seed}");
    println!("sample:                {}", out.display());
    println!("key:                   {}", key.display());
    println!();
    println!("Do not open the key until you have labelled every item.");
    Ok(ExitCode::SUCCESS)
}

fn rules_command(json: bool) -> Result<ExitCode> {
    let cfg = Config::load()?;
    let lessons = cyber_core::lessons::list(&cfg.home)?;
    let rules = repeats::rule_fires(&cfg.home, &lessons);
    if json {
        println!("{}", serde_json::to_string_pretty(&rules)?);
        return Ok(ExitCode::SUCCESS);
    }
    if rules.is_empty() {
        println!("no guard rule has been added from a lesson (cyber guard add --lesson <id>)");
        return Ok(ExitCode::SUCCESS);
    }
    for r in &rules {
        println!(
            "{}  since {}: {} fires, {} asked, {} refused",
            visible(&r.name),
            r.since.date(),
            r.fires,
            r.asked,
            r.refused
        );
    }
    Ok(ExitCode::SUCCESS)
}

fn repeats_headline(this: Option<f64>, before: Option<f64>, backfilled: bool) -> String {
    let then = match before {
        Some(b) => format!("{b:.1} four weeks ago"),
        None if !backfilled => "four weeks ago is not in the groups yet".to_owned(),
        None => "no sessions four weeks ago".to_owned(),
    };
    match this {
        Some(t) => format!("{t:.1} repeats per 100 sessions this week; {then}"),
        None => format!("no sessions this week, so no repeat rate; {then}"),
    }
}

fn repeats_command(weeks: u32, json: bool) -> Result<ExitCode> {
    let cfg = Config::load()?;
    let ws = match cfg.workspace {
        Some(_) => Workspace::load(&cfg).ok(),
        None => None,
    };
    let report = repeats::from_home(&cfg, ws.as_ref(), weeks as usize, OffsetDateTime::now_utc())?;
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(ExitCode::SUCCESS);
    }
    let fmt = |v: Option<f64>| v.map_or_else(|| "–".to_owned(), |x| format!("{x:.1}"));
    let (this, before) = report.headline();
    println!("{}", repeats_headline(this, before, report.backfilled));
    println!();
    println!("week       sessions  corrections  repeats  corrections/100  repeats/100");
    for w in &report.weeks {
        println!(
            "{:<10} {:>8}  {:>11}  {:>7}  {:>15}  {:>11}",
            w.week,
            w.sessions,
            w.corrections,
            w.repeats,
            fmt(w.corrections_per_100),
            fmt(w.repeats_per_100)
        );
    }
    println!();
    println!(
        "week       {:>8}  {:>8}  {:>8}   repeats/100 by route",
        "prose", "guard", "unrouted"
    );
    for w in &report.weeks {
        let cell = |route: repeats::RepeatRoute| {
            w.by_route
                .iter()
                .find(|b| b.route == route)
                .map_or_else(|| "–".to_owned(), |b| fmt(b.repeats_per_100))
        };
        println!(
            "{:<10} {:>8}  {:>8}  {:>8}",
            w.week,
            cell(repeats::RepeatRoute::Prose),
            cell(repeats::RepeatRoute::Guard),
            cell(repeats::RepeatRoute::Unrouted)
        );
    }
    println!();
    let total: usize = report.breakdown.iter().map(|(_, n)| n).sum();
    println!("repeats in the last 30 days: {total}");
    for (cause, n) in &report.breakdown {
        println!("  {:<24} {n}", cause.as_str());
    }
    if !report.backfilled {
        println!();
        println!(
            "Groups reach back to {} only: run `cyber lessons backfill` to place your whole history, and earlier weeks appear.",
            report
                .covered_from
                .map(|c| c.date().to_string())
                .unwrap_or_else(|| "the first scan".to_owned())
        );
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::repeats_headline;

    #[test]
    fn the_repeats_headline_is_a_sentence_when_a_week_has_no_data() {
        assert_eq!(
            repeats_headline(Some(6.5), Some(8.0), true),
            "6.5 repeats per 100 sessions this week; 8.0 four weeks ago"
        );
        assert_eq!(
            repeats_headline(Some(6.5), None, true),
            "6.5 repeats per 100 sessions this week; no sessions four weeks ago"
        );
        assert_eq!(
            repeats_headline(Some(6.5), None, false),
            "6.5 repeats per 100 sessions this week; four weeks ago is not in the groups yet"
        );
        assert_eq!(
            repeats_headline(None, Some(8.0), true),
            "no sessions this week, so no repeat rate; 8.0 four weeks ago"
        );
        assert_eq!(
            repeats_headline(None, None, true),
            "no sessions this week, so no repeat rate; no sessions four weeks ago"
        );
        for line in [
            repeats_headline(None, None, true),
            repeats_headline(Some(1.0), None, false),
        ] {
            assert!(!line.contains('–'), "{line}");
        }
    }
}
