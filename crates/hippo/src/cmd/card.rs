//! `hippo card [--day <date>] [--week] [--out <path>]`: the overview's numbers for a day, or the seven
//! days ending on it, as one image to share and a text version. Read-only,
//! no model call, nothing sent anywhere.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{bail, Context, Result};
use hippo_core::config::Config;
use hippo_core::index::Index;
use hippo_core::rollup::{self, PullDone, Rollup};
use hippo_core::usage;
use hippo_view::replay;
use time::{Date, Duration, OffsetDateTime, UtcOffset};

use crate::card::{self, Facts, Span};

#[derive(clap::Args)]
pub struct Args {
    /// The day, YYYY-MM-DD in local time (default: the last active day)
    #[arg(long, value_name = "DATE")]
    day: Option<String>,
    /// The seven days that end on that day, summed
    #[arg(long)]
    week: bool,
    /// Where to write the PNG (default: $HIPPO_HOME/cards/)
    #[arg(long, value_name = "PATH")]
    out: Option<PathBuf>,
}

pub fn run(args: Args) -> Result<ExitCode> {
    let config = Config::load()?;
    let (Some(rollup), Ok(index)) = (
        Rollup::open(&config.home)?,
        Index::open(&config.home, false),
    ) else {
        println!("Nothing is indexed yet. Run  hippo  to read your agents' history.");
        return Ok(ExitCode::FAILURE);
    };
    let now = OffsetDateTime::now_utc();
    let offset = usage::local_offset_at(now);
    let today = now.to_offset(offset).date();
    let last_active = super::start::pick_day(&rollup, today, offset)?;
    let Some(last_active) = last_active else {
        println!("No session is indexed yet, so there is no day to show.");
        println!("  hippo detect   where hippo looks for agent history");
        return Ok(ExitCode::FAILURE);
    };
    let day = match &args.day {
        Some(text) => Date::parse(
            text,
            time::macros::format_description!("[year]-[month]-[day]"),
        )
        .with_context(|| format!("--day {text}: give a date as YYYY-MM-DD"))?,
        None => last_active,
    };
    let home = &config.home;
    let facts = if args.week {
        week(&rollup, &index, home, day, offset, now)?
    } else {
        one_day(&rollup, &index, home, day, offset, now)?
    };
    if facts.threads == 0 {
        println!(
            "no session on {}; the last active day is {last_active}  (hippo card --day {last_active})",
            if args.week {
                format!("the seven days to {day}")
            } else {
                day.to_string()
            }
        );
        return Ok(ExitCode::FAILURE);
    }

    let words = card::words(&facts);
    let png = card::render(&words);
    let path = match args.out {
        Some(path) => path,
        None => default_path(&config, &facts.span)?,
    };
    std::fs::write(&path, &png).with_context(|| format!("writing {}", path.display()))?;
    print!("{}", card::text(&words));
    println!(
        "wrote {} ({} x {})",
        path.display(),
        card::WIDTH,
        card::HEIGHT
    );
    Ok(ExitCode::SUCCESS)
}

/// The figures the overview shows for `date`.
fn one_day(
    rollup: &Rollup,
    index: &Index,
    home: &Path,
    date: Date,
    offset: UtcOffset,
    now: OffsetDateTime,
) -> Result<Facts> {
    let span = if date == now.to_offset(offset).date() {
        Span::Today(date)
    } else {
        Span::Day(date)
    };
    let day = replay::load(rollup, index, date, offset, now, &HashMap::new())?;
    let (start, end) = rollup::day_range(date, offset);
    let top = rollup
        .sessions_in(start, end)?
        .iter()
        .filter(|s| s.facts.parent.is_none() && !s.facts.automated)
        .count();
    let line = &day.line;
    Ok(Facts {
        span,
        work: line.work,
        threads: line.threads.max(top),
        subs: line.subs,
        merged: merged(rollup, start, end)?,
        waited: line.waited,
        questions: line.questions,
        // No workspace: it only names the rule a correction broke.
        corrections: rollup
            .corrections_in(index, None, home, start, end, now)?
            .len(),
    })
}

/// The seven days that end on `last`: work, wait and questions summed day
/// by day; sessions, pull requests and corrections counted once over the
/// span.
fn week(
    rollup: &Rollup,
    index: &Index,
    home: &Path,
    last: Date,
    offset: UtcOffset,
    now: OffsetDateTime,
) -> Result<Facts> {
    let first = last - Duration::days(6);
    let (mut work, mut waited, mut questions) = (Duration::ZERO, Duration::ZERO, 0);
    let mut date = first;
    while date <= last {
        let line = replay::load(rollup, index, date, offset, now, &HashMap::new())?.line;
        work += line.work;
        waited += line.waited;
        questions += line.questions;
        date = date.next_day().context("a date past the calendar")?;
    }
    let (start, _) = rollup::day_range(first, offset);
    let (_, end) = rollup::day_range(last, offset);
    let sessions = rollup.sessions_in(start, end)?;
    Ok(Facts {
        span: Span::Week { first, last },
        work,
        threads: sessions
            .iter()
            .filter(|s| s.facts.parent.is_none() && !s.facts.automated)
            .count(),
        subs: sessions.iter().filter(|s| s.facts.parent.is_some()).count(),
        merged: merged(rollup, start, end)?,
        waited,
        questions,
        // No workspace: it only names the rule a correction broke.
        corrections: rollup
            .corrections_in(index, None, home, start, end, now)?
            .len(),
    })
}

fn merged(rollup: &Rollup, start: OffsetDateTime, end: OffsetDateTime) -> Result<usize> {
    Ok(rollup
        .pulls_in(start, end)?
        .into_iter()
        .filter(|p| p.done == PullDone::Merged)
        .map(|p| p.url)
        .collect::<HashSet<_>>()
        .len())
}

/// `$HIPPO_HOME/cards/card-<date>.png` (`card-week-<last>.png`), or
/// the system temporary folder when that folder is inside a git work tree.
fn default_path(config: &Config, span: &Span) -> Result<PathBuf> {
    let name = match span {
        Span::Today(d) | Span::Day(d) => format!("card-{d}.png"),
        Span::Week { last, .. } => format!("card-week-{last}.png"),
    };
    let cards = config.home.join("cards");
    let dir = if in_git_tree(&cards) {
        std::env::temp_dir()
    } else {
        std::fs::create_dir_all(&cards).with_context(|| format!("creating {}", cards.display()))?;
        cards
    };
    if !dir.is_dir() {
        bail!("{} is not a folder", dir.display());
    }
    Ok(dir.join(name))
}

/// Whether `dir` or a parent holds `.git`.
fn in_git_tree(dir: &Path) -> bool {
    dir.ancestors().any(|d| d.join(".git").exists())
}

#[cfg(test)]
mod tests {
    use super::*;

    use hippo_core::adapters::Role;
    use hippo_core::incidents::WINDOW_DAYS;
    use hippo_core::index::{SessionSource, Turn};
    use hippo_core::records::Tool;
    use hippo_core::redact::redact;

    /// A synthetic session that starts at `base`: a request, an edit, and a
    /// correction ten minutes in.
    fn corrected_session(index: &mut Index, home: &Path, id: &str, base: OffsetDateTime) {
        let edit = r#"Edit {"file_path":"/w/src/parse.rs","old_string":"let a = 1;","new_string":"let a = input.unwrap();"}"#;
        let rows: [(Role, i64, Option<&str>, &str); 5] = [
            (Role::User, 0, None, "fix the parser"),
            (Role::Tool, 2, Some("Edit"), edit),
            (Role::Tool, 2, Some("Edit"), "The file has been updated."),
            (Role::Assistant, 3, None, "Done."),
            (
                Role::User,
                10,
                None,
                "no, never use unwrap in the parser code again",
            ),
        ];
        let turns: Vec<Turn> = rows
            .iter()
            .enumerate()
            .map(|(i, (role, m, tool, text))| Turn {
                ordinal: i as u32,
                role: *role,
                ts: base + Duration::minutes(*m),
                tool_name: tool.map(str::to_owned),
                text: redact(text),
            })
            .collect();
        let path = home.join(".claude/projects/q").join(format!("{id}.jsonl"));
        let source = SessionSource {
            id,
            tool: Tool::ClaudeCode,
            transcript_path: &path,
            file_hash: id,
        };
        index.replace_session(&source, &turns).unwrap();
    }

    #[test]
    fn a_day_older_than_the_incidents_window_counts_its_corrections() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path();
        let mut index = Index::open(home, true).unwrap();
        let now = OffsetDateTime::now_utc().replace_nanosecond(0).unwrap();
        let noon = |d: Date| d.with_hms(12, 0, 0).unwrap().assume_utc();
        let old_day = (now - Duration::days(WINDOW_DAYS + 6)).date();
        let new_day = (now - Duration::hours(1)).date();
        let new_at = (now - Duration::hours(1)).min(noon(new_day));
        corrected_session(&mut index, home, "o1", noon(old_day));
        corrected_session(&mut index, home, "n1", new_at);
        rollup::refresh_with(home, None, &index, None).unwrap();
        let rollup = Rollup::open(home).unwrap().unwrap();
        let stored = || {
            rollup
                .incidents(OffsetDateTime::UNIX_EPOCH)
                .unwrap()
                .into_iter()
                .map(|i| i.id)
                .collect::<Vec<_>>()
        };
        let before = stored();
        assert_eq!(before.len(), 1, "the table keeps its window");

        let utc = UtcOffset::UTC;
        for (day, id) in [(old_day, "o1"), (new_day, "n1")] {
            // The card's path, for the day and for the week ending on it.
            let facts = one_day(&rollup, &index, home, day, utc, now).unwrap();
            assert_eq!(facts.corrections, 1, "{day}");
            let facts = week(&rollup, &index, home, day, utc, now).unwrap();
            assert_eq!(facts.corrections, 1, "{day}");
            // The overview's path.
            let (start, end) = rollup::day_range(day, utc);
            let list = rollup
                .corrections_in(&index, None, home, start, end, now)
                .unwrap();
            assert_eq!(list.len(), 1, "{day}");
            assert_eq!(list[0].body.chain.session, id);
            assert!(list[0].body.showed.text.contains("never use unwrap"));
        }

        assert_eq!(stored(), before, "the read path writes nothing");
    }

    #[test]
    fn a_folder_under_a_git_tree_is_seen() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join(".git")).unwrap();
        assert!(in_git_tree(&root.path().join("a/b")));
    }
}
