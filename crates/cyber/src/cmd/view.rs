use std::collections::{BTreeSet, HashMap};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result};
use cyber_core::config::{Config, Workspace};
use cyber_core::dream::History;
use cyber_core::lessons::{self, Lesson};
use cyber_core::rollup::Rollup;
use cyber_core::usage;
use cyber_view::brain::Brain;
use cyber_view::dreaming::Dreaming;
use cyber_view::night::{counts, guard, map, morning, note, strip};
use time::{Duration, OffsetDateTime, UtcOffset};

use super::visible;

#[derive(clap::Subcommand)]
pub enum Command {
    #[command(
        about = "The last night pass, the rules waiting for you, and what was applied and rejected"
    )]
    Morning {
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        pick: super::WorkspacePick,
    },
    #[command(about = "Yesterday's activity, the night with its pass, and this morning")]
    Strip {
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        pick: super::WorkspacePick,
    },
    #[command(
        about = "Every note with its folder, flags, reads this week and links, and the map's layout at each zoom level"
    )]
    Map {
        #[arg(long)]
        json: bool,
        #[arg(
            help = "Lay the map out in an arrangement, as a reader does for a person who arranged it: a JSON file `{\"columns\": [[\"folder:Runbooks\", \"note:notes/index.md\"], ...]}`"
        )]
        #[arg(long, value_name = "FILE")]
        arrangement: Option<PathBuf>,
        #[arg(
            help = "Lay cyber's layout out for a view this many points wide and high (`1220x690`), as a reader does: the number of columns that shows the whole map largest there"
        )]
        #[arg(long, value_name = "WxH", value_parser = parse_view)]
        view: Option<(f32, f32)>,
        #[command(flatten)]
        pick: super::WorkspacePick,
    },
    #[command(
        about = "One note's rules, pending rules with their evidence, readers, links and receipts"
    )]
    Note {
        #[arg(help = "The note's path relative to the workspace")]
        path: PathBuf,
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        pick: super::WorkspacePick,
    },
    #[command(about = "The guard's incidents of the last days, in plain words, with what to do")]
    Guard {
        #[arg(help = "Days to cover (1 to 14)")]
        #[arg(long, default_value_t = 7, value_parser = clap::value_parser!(i64).range(1..=14))]
        days: i64,
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        pick: super::WorkspacePick,
    },
    #[command(about = "The top bar's badges and the runner that answers Ask")]
    Counts {
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        pick: super::WorkspacePick,
    },
}

struct Loaded {
    ws: Workspace,
    history: History,
    dreaming: Dreaming,
    lessons: Vec<Lesson>,
    rollup: Option<Rollup>,
    brain: Brain,
    titles: HashMap<PathBuf, String>,
    repeats: Option<cyber_core::lessons::repeats::Report>,
    pending: Vec<cyber_core::fleet::pending::PendingRule>,
    now: OffsetDateTime,
    offset: UtcOffset,
}

fn wants_repeats(command: &Command) -> bool {
    matches!(command, Command::Morning { .. })
}

fn load(with_repeats: bool, pick: &super::WorkspacePick) -> Result<Loaded> {
    let (config, ws) = super::load_in(pick)?;
    let now = OffsetDateTime::now_utc();
    let offset = usage::local_offset_at(now);
    let history = cyber_core::dream::history(&ws)?;
    let dreaming = cyber_view::dreaming::load(&ws, &history)?;
    let lessons = lessons::list(&config.home).unwrap_or_default();
    let rollup = Rollup::open(&config.home).ok().flatten();
    let brain = cyber_view::brain::load(&ws, &history);
    let titles = brain
        .rows
        .iter()
        .map(|r| (r.path.clone(), r.title.clone()))
        .collect();
    let repeats = if with_repeats {
        cyber_core::lessons::repeats::from_home(&config, Some(&ws), 6, now).ok()
    } else {
        None
    };
    let pending = morning::pending_for(&config.home, now);
    Ok(Loaded {
        ws,
        history,
        dreaming,
        lessons,
        rollup,
        brain,
        titles,
        repeats,
        pending,
        now,
        offset,
    })
}

fn morning_of(l: &Loaded) -> morning::Morning {
    morning::build(&morning::Inputs {
        ws: &l.ws,
        history: &l.history,
        dreaming: &l.dreaming,
        lessons: &l.lessons,
        rollup: l.rollup.as_ref(),
        titles: &l.titles,
        repeats: l.repeats.as_ref(),
        pending: &l.pending,
        now: l.now,
        offset: l.offset,
    })
}

fn map_of(l: &Loaded) -> map::NotesMap {
    let m = morning_of(l);
    let fixed: BTreeSet<PathBuf> = m
        .applied
        .iter()
        .filter(|f| !f.reverted)
        .map(|f| f.note.clone())
        .collect();
    let rejected: BTreeSet<PathBuf> = m.rejected.iter().map(|f| f.note.clone()).collect();
    map::build(&map::Inputs {
        ws: &l.ws,
        brain: &l.brain,
        rollup: l.rollup.as_ref(),
        lessons: &l.lessons,
        fixed: &fixed,
        rejected: &rejected,
        now: l.now,
        offset: l.offset,
    })
}

fn parse_view(s: &str) -> Result<(f32, f32), String> {
    let (w, h) = s
        .split_once('x')
        .ok_or_else(|| format!("{s:?} is not WxH, as in 1220x690"))?;
    let n = |v: &str| {
        v.trim()
            .parse::<f32>()
            .ok()
            .filter(|n| *n >= 100. && *n <= 20000.)
            .ok_or_else(|| format!("{v:?} is not a size from 100 to 20000 points"))
    };
    Ok((n(w)?, n(h)?))
}

fn print_json<T: serde::Serialize>(value: &T) -> Result<()> {
    let mut out = std::io::stdout().lock();
    serde_json::to_writer(&mut out, value)?;
    writeln!(out)?;
    Ok(())
}

pub fn run(command: Command) -> Result<ExitCode> {
    let with_repeats = wants_repeats(&command);
    match command {
        Command::Morning { json, pick } => {
            let l = load(with_repeats, &pick)?;
            let m = morning_of(&l);
            if json {
                print_json(&m)?;
            } else {
                print_morning(&m);
            }
        }
        Command::Strip { json, pick } => {
            let l = load(with_repeats, &pick)?;
            let m = morning_of(&l);
            let pass = m.pass.as_ref().map(|p| (p.started, p.ended));
            let s = strip::build(l.rollup.as_ref(), pass, l.now, l.offset);
            if json {
                print_json(&s)?;
            } else {
                println!("Day      {}", visible(&s.day));
                println!("Night    {}", visible(&s.night));
                println!("Morning  {}", visible(&s.morning));
                println!("{}", sparkline(&s.beats, &s.corrections));
            }
        }
        Command::Map {
            json,
            arrangement,
            view,
            pick,
        } => {
            let l = load(with_repeats, &pick)?;
            let mut m = map_of(&l);
            if let Some((w, h)) = view {
                m = m.fitted(w, h);
            }
            if let Some(path) = arrangement {
                let text = std::fs::read_to_string(&path)
                    .with_context(|| format!("reading {}", path.display()))?;
                let arr: map::Arrangement = serde_json::from_str(&text)
                    .with_context(|| format!("{} is not an arrangement", path.display()))?;
                m = m.arranged(&arr);
            }
            if json {
                print_json(&m)?;
            } else {
                println!(
                    "{}\n{}\n{}\n",
                    visible(&m.kicker),
                    visible(&m.headline),
                    visible(&m.lead)
                );
                for f in &m.folders {
                    let name = if f.name.is_empty() {
                        "(top level)".to_owned()
                    } else {
                        visible(&f.name)
                    };
                    println!(
                        "{name}  {}",
                        cyber_view::night::count(f.notes.len(), "note", "notes")
                    );
                    for &i in &f.notes {
                        print_note_line(&m.notes[i]);
                    }
                }
                let pinned: Vec<&map::MapNote> = m
                    .notes
                    .iter()
                    .filter(|n| n.flags.entry || n.flags.required)
                    .collect();
                if !pinned.is_empty() {
                    println!("Every session");
                    for n in pinned {
                        print_note_line(n);
                    }
                }
                println!("\n{} links", m.edges.len());
            }
        }
        Command::Note { path, json, pick } => {
            let l = load(with_repeats, &pick)?;
            let m = map_of(&l);
            let Some(p) = note::build(
                &note::Inputs {
                    ws: &l.ws,
                    map: &m,
                    history: Some(&l.history),
                    lessons: &l.lessons,
                    rollup: l.rollup.as_ref(),
                    now: l.now,
                    offset: l.offset,
                },
                &note_path(&l.ws, &path),
            ) else {
                anyhow::bail!(
                    "no note {} in the notes folder (paths are relative to the workspace, as cyber view map lists them)",
                    path.display()
                );
            };
            if json {
                print_json(&p)?;
            } else {
                println!("{}\n\n{}\n", visible(&p.title), visible(&p.summary));
                println!(
                    "read {}× this week, {} kept, {} changes",
                    p.reads_week, p.rules_kept, p.changes
                );
                for r in &p.rules {
                    println!("  rule: {} ({})", visible(&r.rule), r.kept);
                }
                for r in &p.pending {
                    println!(
                        "{}",
                        format_args!("  waiting: {}  (cyber keep {})", visible(&r.rule), r.id)
                    );
                }
                for (path, title) in &p.links_out {
                    println!(
                        "  links to {}  {}",
                        visible(title),
                        visible(&path.display().to_string())
                    );
                }
                for (path, title) in &p.links_in {
                    println!(
                        "  linked from {}  {}",
                        visible(title),
                        visible(&path.display().to_string())
                    );
                }
                for r in &p.receipts {
                    println!("  {}  {}  {}", r.receipt, r.when, visible(&r.what));
                }
            }
        }
        Command::Guard { days, json, pick } => {
            let (config, _) = super::load_history_in(&pick)?;
            let g = guard_of(&config, days, &|_| false)?;
            if json {
                print_json(&g)?;
            } else {
                println!(
                    "{}\n{}\n{}\n",
                    visible(&g.kicker),
                    visible(&g.headline),
                    visible(&g.lead)
                );
                for i in &g.items {
                    println!(
                        "{}  {}  {}",
                        match i.severity {
                            guard::Severity::Important => "important",
                            guard::Severity::Minor => "minor    ",
                        },
                        i.when,
                        visible(&i.title)
                    );
                    println!("    {}", visible(&i.command));
                    println!("    {}: {}", visible(&i.target), visible(&i.target_note));
                    println!("    what to do: {}", visible(&i.what_to_do));
                }
            }
        }
        Command::Counts { json, pick } => {
            let (config, ws) = super::load_history_in(&pick)?;
            let c = counts_of(&config, ws.as_ref());
            if json {
                print_json(&c)?;
            } else {
                println!("rules waiting      {}", c.rules_waiting);
                println!("sessions waiting   {}", c.sessions_waiting);
                println!("guard (important)  {}", c.guard_important);
                if let Some(t) = &c.indexed {
                    println!("indexed            {}", visible(t));
                }
                if let Some(a) = &c.ask {
                    println!("ask                {}", visible(&a.label));
                }
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn note_path(ws: &Workspace, path: &Path) -> PathBuf {
    let p = cyber_core::notes::normalise(path);
    if ws.root.join(&p).is_file() {
        p
    } else {
        cyber_core::notes::normalise(&ws.notes_dir)
            .strip_prefix(&ws.root)
            .map(|d| d.join(&p))
            .unwrap_or(p)
    }
}

fn print_note_line(n: &map::MapNote) {
    let chip = n
        .flags
        .chip()
        .map(|c| format!("  [{}]", visible(&c.0)))
        .unwrap_or_default();
    println!("  {}  {}{chip}", visible(&n.title), n.reads_label());
}

pub fn guard_of(
    config: &Config,
    days: i64,
    dismissed: &dyn Fn(&str) -> bool,
) -> Result<guard::Guard> {
    let now = OffsetDateTime::now_utc();
    let offset = usage::local_offset_at(now);
    let rollup = Rollup::open(&config.home)?;
    let (list, sessions, titles) = match &rollup {
        Some(r) => {
            let since = now - Duration::days(days);
            let list = r.incidents(since)?;
            let sessions = r
                .sessions_in(since, now)?
                .iter()
                .filter(|s| s.facts.parent.is_none() && !s.facts.automated)
                .count();
            (list, sessions, r.titles().unwrap_or_default())
        }
        None => (Vec::new(), 0, HashMap::new()),
    };
    Ok(guard::build(
        &list,
        dismissed,
        sessions,
        days,
        &|id| titles.get(id).cloned(),
        now,
        offset,
    ))
}

pub fn counts_of(config: &Config, ws: Option<&Workspace>) -> counts::Counts {
    let now = OffsetDateTime::now_utc();
    let offset = usage::local_offset_at(now);
    let rules_waiting = lessons::pending(&config.home).map_or(0, |l| l.len());
    let guard_important = guard_of(config, 7, &|_| false).map_or(0, |g| g.important);
    let roots = cyber_core::adapters::transcript_roots(config);
    let sessions_waiting = usage::Snapshot::read(&config.home, &roots, now, offset)
        .ok()
        .map(|snap| {
            let rollup = Rollup::open(&config.home).ok().flatten();
            cyber_view::fleet::build(&cyber_view::fleet::Inputs {
                now,
                offset,
                roots: &roots,
                rollup: rollup.as_ref(),
                usage: &snap,
            })
            .waiting()
            .count()
        })
        .unwrap_or(0);
    let status = match ws {
        Some(ws) => cyber_view::status::load(config, ws, now),
        None => cyber_view::status::load_history(config, now),
    };
    let ask = cyber_core::runners::plan(config)
        .ok()
        .and_then(|p| counts::asker(&p));
    counts::Counts {
        rules_waiting,
        sessions_waiting,
        guard_important,
        indexed: status.last_ingest.map(|t| cyber_view::night::hm(t, offset)),
        index_failed: status.errors.first().cloned(),
        ask,
    }
}

fn print_morning(m: &morning::Morning) {
    println!(
        "{}\n{}\n{}\n",
        visible(&m.kicker),
        visible(&m.headline),
        visible(&m.lead)
    );
    let f = &m.figures;
    println!(
        "{} rules waiting · {} notes fixed · {} fixes rejected · {} notes checked\n",
        f.rules_waiting, f.notes_fixed, f.fixes_rejected, f.notes_checked
    );
    if !m.rules.is_empty() {
        println!("Waiting for you");
        for r in &m.rules {
            println!("  {}  {}", visible(&r.from), visible(&r.rule));
            for e in &r.evidence {
                let words = e.said.as_deref().or(e.failed.as_deref()).unwrap_or("");
                println!("      {}  {}", e.when, visible(words));
            }
            if let Some(n) = &r.note_label {
                println!(
                    "{}",
                    format_args!("      into {}  (cyber keep {})", visible(n), r.id)
                );
            }
        }
        println!();
    }
    if !m.pending.is_empty() {
        println!("Not yet decided for the fleet");
        for p in &m.pending {
            println!(
                "  {}  ({}; id {})",
                visible(&p.label),
                p.words,
                cyber_core::fleet::marks::short_id(&p.key)
            );
        }
        if let Some(note) = &m.pending_note {
            println!("  {}", visible(note));
        }
        println!();
    }
    if !m.applied.is_empty() {
        println!("Applied overnight");
        for x in &m.applied {
            match &x.was {
                Some(w) => println!(
                    "  {}: “{}” → {}",
                    visible(&x.title),
                    visible(w),
                    visible(&x.now)
                ),
                None => println!("  {}: added “{}”", visible(&x.title), visible(&x.now)),
            }
            if let Some(u) = &x.undo {
                println!("      undo: cyber {}", visible(&u.join(" ")));
            }
        }
        println!();
    }
    if !m.rejected.is_empty() {
        println!("Rejected by the second model");
        for x in &m.rejected {
            println!("  {}: {}", visible(&x.title), visible(&x.reason));
        }
    }
}

fn sparkline(beats: &[u32], corrections: &[usize]) -> String {
    const BARS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    let max = beats.iter().copied().max().unwrap_or(0).max(1) as f32;
    beats
        .iter()
        .enumerate()
        .map(|(k, &b)| {
            if corrections.contains(&k) {
                '!'
            } else if b == 0 {
                ' '
            } else {
                BARS[((b as f32 / max) * 7.).round() as usize]
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_morning_computes_the_repeats_scan() {
        assert!(wants_repeats(&Command::Morning {
            json: true,
            pick: Default::default()
        }));
        assert!(!wants_repeats(&Command::Strip {
            json: true,
            pick: Default::default()
        }));
        assert!(!wants_repeats(&Command::Map {
            json: true,
            arrangement: None,
            view: None,
            pick: Default::default(),
        }));
        assert!(!wants_repeats(&Command::Note {
            path: PathBuf::from("notes/a.md"),
            json: true,
            pick: Default::default(),
        }));
    }
}
