pub mod counts;
pub mod fit;
pub mod guard;
pub mod map;
pub mod morning;
pub mod note;
pub mod reach;
pub mod recent;
pub mod strip;

use serde::Serialize;
use time::{OffsetDateTime, UtcOffset};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Agent {
    pub code: String,
    pub name: String,
}

pub const KNOWN: [(&str, &str, &str, &str); 8] = [
    ("cc", "claude-code", "Claude Code", "claude-code"),
    ("cx", "codex", "Codex", "codex"),
    ("cu", "cursor", "Cursor", "cursor"),
    ("gm", "gemini-cli", "Gemini CLI", "gemini-cli"),
    ("oc", "opencode", "OpenCode", "opencode"),
    ("ds", "dsh", "DeepSeek Harness", "deepseek"),
    ("mu", "muse", "Muse", "muse"),
    ("co", "command-code", "Command Code", "command-code"),
];

pub const OTHER: &str = "other";

impl Agent {
    pub fn known(&self) -> bool {
        KNOWN.iter().any(|(code, ..)| *code == self.code)
    }
}

pub fn agent(tool: &str) -> Agent {
    let tool = match tool {
        "claude" => "claude-code",
        "gemini" => "gemini-cli",
        other => other,
    };
    match KNOWN.iter().find(|(_, t, ..)| *t == tool) {
        Some((code, _, name, _)) => Agent {
            code: (*code).into(),
            name: (*name).into(),
        },
        None => Agent {
            code: OTHER.into(),
            name: tool.to_owned(),
        },
    }
}

pub fn hm(t: OffsetDateTime, offset: UtcOffset) -> String {
    let t = t.to_offset(offset);
    format!("{:02}:{:02}", t.hour(), t.minute())
}

pub fn day_hm(t: OffsetDateTime, now: OffsetDateTime, offset: UtcOffset) -> String {
    let (lt, ln) = (t.to_offset(offset), now.to_offset(offset));
    if lt.date() == ln.date() {
        hm(t, offset)
    } else {
        format!("{} {}", weekday(lt.date()), hm(t, offset))
    }
}

pub fn weekday(d: time::Date) -> &'static str {
    use time::Weekday::*;
    match d.weekday() {
        Monday => "Mon",
        Tuesday => "Tue",
        Wednesday => "Wed",
        Thursday => "Thu",
        Friday => "Fri",
        Saturday => "Sat",
        Sunday => "Sun",
    }
}

pub fn long_date(d: time::Date) -> String {
    use time::Weekday::*;
    let day = match d.weekday() {
        Monday => "Monday",
        Tuesday => "Tuesday",
        Wednesday => "Wednesday",
        Thursday => "Thursday",
        Friday => "Friday",
        Saturday => "Saturday",
        Sunday => "Sunday",
    };
    format!("{day} {} {}", d.day(), d.month())
}

pub fn took(secs: i64) -> String {
    let secs = secs.max(0);
    if secs < 60 {
        format!("{secs} s")
    } else if secs < 3600 {
        format!("{} min {} s", secs / 60, secs % 60)
    } else {
        format!("{} h {} min", secs / 3600, (secs % 3600) / 60)
    }
}

pub fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

pub fn summary_of(note: &cyber_core::notes::Note, max: usize) -> String {
    let raw = String::from_utf8_lossy(&note.raw_frontmatter);
    if let Some(s) = raw.lines().find_map(|l| l.strip_prefix("summary:")) {
        let s = s.trim().trim_matches('"').trim_matches('\'').trim();
        if !s.is_empty() {
            return crate::edition::sentences(&crate::text::visible(s), max);
        }
    }
    let body = String::from_utf8_lossy(&note.body);
    let mut para = String::new();
    let mut fenced = false;
    for line in body.lines() {
        let t = line.trim();
        if t.starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced || t.starts_with('#') || t.starts_with('|') || t.starts_with("<!--") {
            if !para.is_empty() {
                break;
            }
            continue;
        }
        if t.is_empty() {
            if !para.is_empty() {
                break;
            }
            continue;
        }
        if !para.is_empty() {
            para.push(' ');
        }
        para.push_str(t.trim_start_matches(['-', '*', '>', ' ']));
    }
    let plain = crate::edition::plain(&para.replace("[[", "").replace("]]", ""));
    let plain = crate::text::visible(plain.trim());
    let first = match plain.find(". ") {
        Some(i) => plain[..=i].to_owned(),
        None => plain,
    };
    crate::edition::sentences(&first, max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agents_have_badges() {
        assert_eq!(agent("claude-code").code, "cc");
        assert_eq!(agent("claude").name, "Claude Code");
        assert_eq!(agent("codex").code, "cx");
        assert_eq!(agent("gemini").name, "Gemini CLI");
        for tool in ["zed", "copilot", "cuda-agent", "dsx"] {
            let a = agent(tool);
            assert_eq!(a.code, OTHER, "{tool}");
            assert!(!a.known());
            assert_eq!(a.name, tool);
        }
        for (code, tool, name, _) in KNOWN {
            let a = agent(tool);
            assert_eq!((a.code.as_str(), a.name.as_str()), (code, name));
            assert!(a.known());
        }
    }

    #[test]
    fn durations_read_plainly() {
        assert_eq!(took(38), "38 s");
        assert_eq!(took(252), "4 min 12 s");
        assert_eq!(took(3900), "1 h 5 min");
    }

    #[test]
    fn summaries_prefer_frontmatter_then_first_sentence() {
        let note = |fm: &str, body: &str| cyber_core::notes::Note {
            path: "n.md".into(),
            raw_frontmatter: fm.as_bytes().to_vec(),
            body: body.as_bytes().to_vec(),
            frontmatter: Default::default(),
            frontmatter_error: None,
            frontmatter_warnings: Vec::new(),
        };
        assert_eq!(
            summary_of(
                &note("---\nsummary: How previews run.\n---\n", "# T\n\nOther."),
                80
            ),
            "How previews run."
        );
        assert_eq!(
            summary_of(
                &note(
                    "",
                    "# Title\n\nPreviews use [[Staging]] data. They run on 4310.\n"
                ),
                80
            ),
            "Previews use Staging data."
        );
    }
}

#[derive(Debug, Clone)]
pub struct Night {
    pub morning: morning::Morning,
    pub strip: strip::Strip,
    pub map: map::NotesMap,
    pub incidents: Vec<cyber_core::incidents::Incident>,
    pub week_sessions: usize,
    pub titles: std::collections::HashMap<String, String>,
    pub asker: Option<counts::Asker>,
    pub runners: Vec<counts::Asker>,
    pub reaches: Vec<reach::Reach>,
}

impl Night {
    pub fn set_repeats(&mut self, report: Option<&cyber_core::lessons::repeats::Report>) {
        self.morning.repeats = report.map(morning::Repeats::of);
    }

    pub fn guard(
        &self,
        dismissed: &dyn Fn(&str) -> bool,
        now: OffsetDateTime,
        offset: UtcOffset,
    ) -> guard::Guard {
        guard::build(
            &self.incidents,
            dismissed,
            self.week_sessions,
            7,
            &|id| self.titles.get(id).cloned(),
            now,
            offset,
        )
    }
}

pub fn repeats(
    cfg: &cyber_core::config::Config,
    ws: &cyber_core::config::Workspace,
    now: OffsetDateTime,
) -> Option<cyber_core::lessons::repeats::Report> {
    cyber_core::lessons::repeats::from_home(cfg, Some(ws), 6, now).ok()
}

pub fn load(
    cfg: &cyber_core::config::Config,
    ws: &cyber_core::config::Workspace,
    now: OffsetDateTime,
    offset: UtcOffset,
    delivery: &crate::delivery::Delivery,
) -> cyber_core::error::Result<Night> {
    load_with(cfg, ws, now, offset, delivery, None)
}

pub fn load_with(
    cfg: &cyber_core::config::Config,
    ws: &cyber_core::config::Workspace,
    now: OffsetDateTime,
    offset: UtcOffset,
    delivery: &crate::delivery::Delivery,
    compute: Option<&dyn Fn() -> Option<cyber_core::lessons::repeats::Report>>,
) -> cyber_core::error::Result<Night> {
    use std::collections::{BTreeSet, HashMap};
    use std::path::PathBuf;
    let history = cyber_core::dream::history(ws)?;
    let dreaming = crate::dreaming::load(ws, &history)?;
    let lessons = cyber_core::lessons::list(&cfg.home).unwrap_or_default();
    let rollup = cyber_core::rollup::Rollup::open(&cfg.home).ok().flatten();
    let brain = crate::brain::load(ws, &history);
    let note_titles: HashMap<PathBuf, String> = brain
        .rows
        .iter()
        .map(|r| (r.path.clone(), r.title.clone()))
        .collect();
    let repeats = compute.and_then(|compute| compute());
    let pending = morning::pending_for(&cfg.home, now);
    let morning = morning::build(&morning::Inputs {
        ws,
        history: &history,
        dreaming: &dreaming,
        lessons: &lessons,
        rollup: rollup.as_ref(),
        titles: &note_titles,
        repeats: repeats.as_ref(),
        pending: &pending,
        now,
        offset,
    });
    let pass = morning.pass.as_ref().map(|p| (p.started, p.ended));
    let strip = strip::build(rollup.as_ref(), pass, now, offset);
    let fixed: BTreeSet<PathBuf> = morning
        .applied
        .iter()
        .filter(|f| !f.reverted)
        .map(|f| f.note.clone())
        .collect();
    let rejected: BTreeSet<PathBuf> = morning.rejected.iter().map(|f| f.note.clone()).collect();
    let map = map::build(&map::Inputs {
        ws,
        brain: &brain,
        rollup: rollup.as_ref(),
        lessons: &lessons,
        fixed: &fixed,
        rejected: &rejected,
        now,
        offset,
    });
    let since = now - time::Duration::days(7);
    let (incidents, week_sessions, titles) = match &rollup {
        Some(r) => (
            r.incidents(since).unwrap_or_default(),
            r.sessions_in(since, now)
                .unwrap_or_default()
                .iter()
                .filter(|s| s.facts.parent.is_none() && !s.facts.automated)
                .count(),
            r.titles().unwrap_or_default(),
        ),
        None => (Vec::new(), 0, HashMap::new()),
    };
    let plan = cyber_core::runners::plan(cfg).ok();
    let asker = plan.as_ref().and_then(counts::asker);
    let runners = plan.as_ref().map(counts::runners).unwrap_or_default();
    Ok(Night {
        morning,
        strip,
        map,
        incidents,
        week_sessions,
        titles,
        asker,
        runners,
        reaches: reach::reaches(delivery),
    })
}
