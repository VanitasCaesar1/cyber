use std::process::ExitCode;

use anyhow::{bail, Result};
use cyber_core::changes::{self, Change, Changes, Waiting};
use cyber_core::config::Config;
use cyber_core::lessons::{self, Keeper};
use cyber_core::usage::local_offset_at;
use time::format_description::FormatItem;
use time::macros::format_description;
use time::{Date, OffsetDateTime, UtcOffset};

const DATE: &[FormatItem<'static>] = format_description!("[year]-[month]-[day]");
const DAY: &[FormatItem<'static>] =
    format_description!("[day padding:none] [month repr:short] [year]");
const DAY_TIME: &[FormatItem<'static>] =
    format_description!("[day padding:none] [month repr:short] [hour]:[minute]");

#[derive(clap::Args)]
pub struct Args {
    #[arg(help = "Print the changes as JSON")]
    #[arg(long)]
    json: bool,
    #[arg(
        help = "Start of the range, a local date (YYYY-MM-DD), inclusive; with it, last seen does not move"
    )]
    #[arg(long, value_name = "DATE")]
    since: Option<String>,
    #[arg(
        help = "End of the range, a local date (YYYY-MM-DD), exclusive; with it, last seen does not move"
    )]
    #[arg(long, value_name = "DATE")]
    until: Option<String>,
}

pub fn run(args: Args) -> Result<ExitCode> {
    let since = args.since.as_deref().map(|d| local_midnight(d, "--since"));
    let until = args.until.as_deref().map(|d| local_midnight(d, "--until"));
    let (since, until) = (since.transpose()?, until.transpose()?);
    let ranged = since.is_some() || until.is_some();
    let config = Config::load()?;
    let now = OffsetDateTime::now_utc();
    let found = Changes::load(&config.home, since, until, now)?;
    if ranged && found.since >= found.until {
        bail!(
            "the range is empty: it starts {} and ends {}",
            day(found.since),
            day(found.until)
        );
    }
    if args.json {
        println!("{}", serde_json::to_string_pretty(&found)?);
    } else {
        print!("{}", text(&found, now));
    }
    if !ranged {
        if let Err(err) = changes::seen(&config.home, now) {
            eprintln!("digest: could not record that you have seen this: {err}");
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn local_midnight(text: &str, flag: &str) -> Result<OffsetDateTime> {
    let Ok(date) = Date::parse(text, DATE) else {
        bail!("{flag} takes a date such as 2026-12-14, not {text}");
    };
    let guess = local_offset_at(date.midnight().assume_utc());
    let first = date.midnight().assume_offset(guess);
    let again = local_offset_at(first);
    Ok(if again == guess {
        first
    } else {
        date.midnight().assume_offset(again)
    })
}

fn day(t: OffsetDateTime) -> String {
    let t = t.to_offset(local_offset_at(t));
    t.format(DAY).unwrap_or_default()
}

fn day_time(t: OffsetDateTime) -> String {
    let t = t.to_offset(local_offset_at(t));
    t.format(DAY_TIME).unwrap_or_default()
}

fn who(c: &Change) -> Option<&'static str> {
    Some(match (c.by?, c.origin.as_deref()) {
        (Keeper::Person, _) => "by you",
        (Keeper::Agent, Some("remember")) => "by an agent, from your words",
        (Keeper::Agent, _) => "by an agent, from your answer",
        (Keeper::Auto, _) => "automatically",
    })
}

fn section(out: &mut String, heading: &str, list: &[Change]) {
    if list.is_empty() {
        return;
    }
    out.push_str(&format!("\n{heading} ({})\n", list.len()));
    for c in list {
        let mut tags = vec![c.scope.clone()];
        tags.extend(who(c).map(str::to_owned));
        tags.push(day_time(c.at));
        out.push_str(&format!(
            "  {}  ({})\n    {}\n",
            super::one_line(&c.title),
            tags.join(", "),
            super::one_line(&c.rule)
        ));
        if let Some(reason) = &c.reason {
            out.push_str(&format!("    why: {}\n", super::one_line(reason)));
        }
        match &c.reverse {
            Some(command) => out.push_str(&format!("    to reverse: {command}\n")),
            None => out.push_str(&format!("    id: {}\n", c.id)),
        }
    }
}

fn waiting(out: &mut String, list: &[Waiting]) {
    if list.is_empty() {
        return;
    }
    out.push_str(&format!("\nWaiting for you ({})\n", list.len()));
    for w in list {
        let from = match w.origin.as_deref() {
            Some("remember") => ", from your words",
            _ => "",
        };
        let only = w
            .repository
            .as_deref()
            .map(|key| format!(", reaches only sessions in {}", super::one_line(key)))
            .unwrap_or_default();
        out.push_str(&format!(
            "  {}  (seen in {}{from}{only})\n    {}\n",
            super::one_line(&w.title),
            count(w.sessions, "session", "sessions"),
            super::one_line(&w.rule)
        ));
        if let Some(reason) = &w.reason {
            out.push_str(&format!(
                "    waiting because: {}\n",
                super::one_line(reason)
            ));
        }
        out.push_str(&format!(
            "    keep: cyber keep {}   dismiss: cyber dismiss {}\n",
            w.id, w.id
        ));
    }
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn text(found: &Changes, now: OffsetDateTime) -> String {
    let mut out = format!(
        "Cyber's changes, {} to {}\n",
        day_time(found.since),
        day_time(found.until)
    );
    section(&mut out, "Kept", &found.kept);
    section(&mut out, "Undone", &found.undone);
    section(&mut out, "Replaced", &found.replaced);
    section(&mut out, "Dismissed", &found.dismissed);
    section(&mut out, "Retired", &found.retired);
    section(&mut out, "Declined by the reviewer", &found.declined);
    waiting(&mut out, &found.waiting);
    if found.from_sources > 0 {
        out.push_str(&format!(
            "\n{}\n",
            lessons::retire_sources_hint(found.from_sources)
        ));
    }
    if let Some(line) = found.health.as_ref().and_then(|h| {
        let offset: UtcOffset = local_offset_at(now);
        h.line(now, offset)
    }) {
        out.push_str(&format!("\n{line}\n"));
    }
    if found.is_empty() {
        out.push_str("\nNothing changed in this range.\n");
    }
    out
}
