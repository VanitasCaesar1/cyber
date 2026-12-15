use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use cyber_core::changes::{self, Change, Changes, Health, Waiting};
use cyber_core::lessons::{self, Keeper, Lesson};
use cyber_core::usage::local_offset_at;
use time::{Date, Duration, OffsetDateTime};

use crate::State;
use crate::data::local_date;
use crate::shell::Section;

pub const KEEP_DAYS: i64 = 90;
pub const WEEK_DAYS: i64 = 7;
pub const MORE_DAYS: i64 = 14;

#[derive(Clone, Debug, PartialEq)]
pub struct Activity {
    pub changes: Changes,
    pub today: Date,
    pub health_line: Option<String>,
}

impl Activity {
    pub fn build(lessons: &[Lesson], health: Option<Health>, now: OffsetDateTime) -> Activity {
        let today = local_date(now);
        let since = local_midnight(today - Duration::days(KEEP_DAYS - 1));
        let until = local_midnight(today + Duration::days(1));
        let offset = local_offset_at(now);
        let health_line = health
            .as_ref()
            .filter(|h| h.off(now))
            .and_then(|h| h.line(now, offset))
            .map(|line| line.replace('`', ""));
        Activity {
            changes: Changes::build(lessons, health, since, until, now),
            today,
            health_line,
        }
    }

    pub fn read(home: &Path, now: OffsetDateTime) -> Activity {
        let all = lessons::list(home).unwrap_or_default();
        Activity::build(&all, changes::read_health(home), now)
    }

    pub fn empty(now: OffsetDateTime) -> Activity {
        Activity::build(&[], None, now)
    }

    pub fn shown(&self, days: i64) -> Changes {
        let (since, until) = self.range(days);
        within(&self.changes, since, until)
    }

    pub fn range(&self, days: i64) -> (OffsetDateTime, OffsetDateTime) {
        (
            local_midnight(self.today - Duration::days(days.max(1) - 1)),
            local_midnight(self.today + Duration::days(1)),
        )
    }

    pub fn older(&self, days: i64) -> bool {
        let (since, _) = self.range(days);
        let any = |list: &[Change]| list.iter().any(|c| c.at < since);
        any(&self.changes.kept)
            || any(&self.changes.undone)
            || any(&self.changes.replaced)
            || any(&self.changes.dismissed)
            || any(&self.changes.retired)
            || any(&self.changes.declined)
    }
}

pub fn local_midnight(day: Date) -> OffsetDateTime {
    let guess = local_offset_at(day.midnight().assume_utc());
    let first = day.midnight().assume_offset(guess);
    let again = local_offset_at(first);
    if again == guess {
        first
    } else {
        day.midnight().assume_offset(again)
    }
}

pub fn within(all: &Changes, since: OffsetDateTime, until: OffsetDateTime) -> Changes {
    let keep = |list: &[Change]| -> Vec<Change> {
        list.iter()
            .filter(|c| c.at >= since && c.at < until)
            .cloned()
            .collect()
    };
    Changes {
        version: all.version,
        since,
        until,
        kept: keep(&all.kept),
        undone: keep(&all.undone),
        replaced: keep(&all.replaced),
        dismissed: keep(&all.dismissed),
        retired: keep(&all.retired),
        declined: keep(&all.declined),
        waiting: all.waiting.clone(),
        from_sources: all.from_sources,
        health: all.health.clone(),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    All,
    Kept,
    Undone,
    Replaced,
    Dismissed,
    Retired,
    Declined,
    Waiting,
}

impl Filter {
    pub const ALL: [Filter; 8] = [
        Filter::All,
        Filter::Kept,
        Filter::Undone,
        Filter::Replaced,
        Filter::Dismissed,
        Filter::Retired,
        Filter::Declined,
        Filter::Waiting,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Filter::All => "All",
            Filter::Kept => "Kept",
            Filter::Undone => "Undone",
            Filter::Replaced => "Replaced",
            Filter::Dismissed => "Dismissed",
            Filter::Retired => "Retired",
            Filter::Declined => "Declined",
            Filter::Waiting => "Waiting",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Filter::All => "all",
            Filter::Kept => "kept",
            Filter::Undone => "undone",
            Filter::Replaced => "replaced",
            Filter::Dismissed => "dismissed",
            Filter::Retired => "retired",
            Filter::Declined => "declined",
            Filter::Waiting => "waiting",
        }
    }

    pub fn count(self, c: &Changes) -> usize {
        match self {
            Filter::All => c.change_count() + c.waiting.len(),
            Filter::Kept => c.kept.len(),
            Filter::Undone => c.undone.len(),
            Filter::Replaced => c.replaced.len(),
            Filter::Dismissed => c.dismissed.len(),
            Filter::Retired => c.retired.len(),
            Filter::Declined => c.declined.len(),
            Filter::Waiting => c.waiting.len(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Who {
    #[default]
    Anyone,
    You,
    Agent,
    Auto,
}

impl Who {
    pub const ALL: [Who; 4] = [Who::Anyone, Who::You, Who::Agent, Who::Auto];

    pub fn label(self) -> &'static str {
        match self {
            Who::Anyone => "Anyone",
            Who::You => "You",
            Who::Agent => "An agent",
            Who::Auto => "Automatically",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Who::Anyone => "anyone",
            Who::You => "you",
            Who::Agent => "agent",
            Who::Auto => "auto",
        }
    }

    pub fn of(change: &Change) -> Who {
        match change.by {
            Some(Keeper::Agent) => Who::Agent,
            Some(Keeper::Auto) => Who::Auto,
            Some(Keeper::Person) | None => Who::You,
        }
    }

    pub fn matches(self, change: &Change) -> bool {
        self == Who::Anyone || Who::of(change) == self
    }

    pub fn count(self, c: &Changes) -> usize {
        c.kept.iter().filter(|k| self.matches(k)).count()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub kept_by_you: usize,
    pub kept_by_agent: usize,
    pub kept_automatically: usize,
    pub undone: usize,
    pub dismissed: usize,
    pub retired: usize,
    pub waiting: usize,
}

impl Counts {
    pub fn of(c: &Changes) -> Counts {
        Counts {
            kept_by_you: Who::You.count(c),
            kept_by_agent: Who::Agent.count(c),
            kept_automatically: Who::Auto.count(c),
            undone: c.undone.len(),
            dismissed: c.dismissed.len(),
            retired: c.retired.len(),
            waiting: c.waiting.len(),
        }
    }

    pub fn total(&self) -> usize {
        self.kept_by_you
            + self.kept_by_agent
            + self.kept_automatically
            + self.undone
            + self.dismissed
            + self.retired
            + self.waiting
    }
}

pub fn week(a: &Activity) -> Counts {
    Counts::of(&a.shown(WEEK_DAYS))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Kept,
    Undone,
    Replaced,
    Dismissed,
    Retired,
    Declined,
}

impl Kind {
    pub fn words(self) -> &'static str {
        match self {
            Kind::Kept => "Kept",
            Kind::Undone => "Undone",
            Kind::Replaced => "Replaced",
            Kind::Dismissed => "Dismissed",
            Kind::Retired => "Retired",
            Kind::Declined => "Declined by the reviewer",
        }
    }

    pub fn tally(self) -> &'static str {
        match self {
            Kind::Kept => "kept",
            Kind::Undone => "undone",
            Kind::Replaced => "replaced",
            Kind::Dismissed => "dismissed",
            Kind::Retired => "retired",
            Kind::Declined => "declined",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: String,
    pub title: String,
    pub rule: String,
    pub kind: Kind,
    pub by: Option<&'static str>,
    pub scope: String,
    pub at: OffsetDateTime,
    pub reason: Option<String>,
    pub reverse: Option<String>,
}

pub fn by_words(change: &Change) -> Option<&'static str> {
    Some(match (change.by?, change.origin.as_deref()) {
        (Keeper::Person, _) => "by you",
        (Keeper::Agent, Some("remember")) => "by an agent, from your words",
        (Keeper::Agent, _) => "by an agent, from your answer",
        (Keeper::Auto, _) => "automatically",
    })
}

fn row_of(change: &Change, kind: Kind) -> Row {
    Row {
        id: change.id.to_string(),
        title: change.title.clone(),
        rule: change.rule.clone(),
        kind,
        by: if kind == Kind::Kept {
            by_words(change)
        } else {
            None
        },
        scope: change.scope.clone(),
        at: change.at,
        reason: change.reason.clone(),
        reverse: change.reverse.clone(),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Day {
    pub date: Date,
    pub rows: Vec<Row>,
}

impl Day {
    pub fn summary(&self) -> String {
        const ORDER: [Kind; 6] = [
            Kind::Kept,
            Kind::Undone,
            Kind::Replaced,
            Kind::Dismissed,
            Kind::Retired,
            Kind::Declined,
        ];
        ORDER
            .iter()
            .filter_map(|kind| {
                let n = self.rows.iter().filter(|r| r.kind == *kind).count();
                (n > 0).then(|| format!("{} {n}", kind.tally()))
            })
            .collect::<Vec<_>>()
            .join(" · ")
    }
}

pub fn days(c: &Changes, filter: Filter, who: Who) -> Vec<Day> {
    let lists: [(&[Change], Kind, Filter); 6] = [
        (&c.kept, Kind::Kept, Filter::Kept),
        (&c.undone, Kind::Undone, Filter::Undone),
        (&c.replaced, Kind::Replaced, Filter::Replaced),
        (&c.dismissed, Kind::Dismissed, Filter::Dismissed),
        (&c.retired, Kind::Retired, Filter::Retired),
        (&c.declined, Kind::Declined, Filter::Declined),
    ];
    let mut by_day: BTreeMap<Date, Vec<Row>> = BTreeMap::new();
    for (list, kind, owner) in lists {
        if filter != Filter::All && filter != owner {
            continue;
        }
        for change in list {
            if kind == Kind::Kept && filter == Filter::Kept && !who.matches(change) {
                continue;
            }
            by_day
                .entry(local_date(change.at))
                .or_default()
                .push(row_of(change, kind));
        }
    }
    by_day
        .into_iter()
        .rev()
        .map(|(date, mut rows)| {
            rows.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| b.id.cmp(&a.id)));
            Day { date, rows }
        })
        .collect()
}

pub fn waiting(c: &Changes, filter: Filter) -> &[Waiting] {
    if matches!(filter, Filter::All | Filter::Waiting) {
        &c.waiting
    } else {
        &[]
    }
}

pub fn from_sources(c: &Changes, filter: Filter) -> Option<usize> {
    (c.from_sources > 0 && matches!(filter, Filter::All | Filter::Waiting))
        .then_some(c.from_sources)
}

pub struct View {
    pub filter: Filter,
    pub who: Who,
    pub days: i64,
    pub flipped: BTreeSet<Date>,
}

impl View {
    pub fn is_open(&self, day: Date) -> bool {
        (self.filter != Filter::All) != self.flipped.contains(&day)
    }

    pub fn toggle(&mut self, day: Date) {
        if !self.flipped.remove(&day) {
            self.flipped.insert(day);
        }
    }
}

impl Default for View {
    fn default() -> View {
        View {
            filter: Filter::All,
            who: Who::Anyone,
            days: WEEK_DAYS,
            flipped: BTreeSet::new(),
        }
    }
}

impl State {
    pub fn activity(&self) -> Option<&Activity> {
        self.home_data().map(|d| &d.activity)
    }

    pub fn open_activity(&mut self, filter: Filter, who: Who) {
        self.go(Section::Activity);
        self.search.open = false;
        self.acts.sheet = None;
        self.activity_view.filter = filter;
        self.activity_view.who = who;
        self.activity_view.days = WEEK_DAYS;
        self.activity_view.flipped.clear();
    }

    pub fn choose_filter(&mut self, filter: Filter) {
        if self.activity_view.filter != filter {
            self.activity_view.flipped.clear();
        }
        self.activity_view.filter = filter;
        self.activity_view.who = Who::Anyone;
    }

    pub fn toggle_day(&mut self, day: Date) {
        self.activity_view.toggle(day);
    }

    pub fn choose_who(&mut self, who: Who) {
        self.activity_view.who = who;
    }

    pub fn show_more_days(&mut self) {
        self.activity_view.days = (self.activity_view.days + MORE_DAYS).min(KEEP_DAYS);
    }

    pub fn see_home(&mut self) -> bool {
        let shown = self.section == Section::Home
            && !self.parts
            && !self.welcome_open()
            && !self.welcome_asking()
            && self.data.data().is_some();
        if !shown {
            self.home_seen = false;
            return false;
        }
        if self.home_seen || self.person.refusal().is_some() || !self.home.is_dir() {
            return false;
        }
        self.home_seen = true;
        let _ = changes::seen(&self.home, OffsetDateTime::now_utc());
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cyber_core::lessons::Lesson;
    use time::macros::{date, datetime};

    fn lesson(id: u32, status: &str, extra: serde_json::Value) -> Lesson {
        let at = "2026-12-08T10:00:00Z";
        let mut record = serde_json::json!({
            "id": format!("01J00000000000000000000{id:03}"),
            "kind": "correction",
            "key": format!("k{id}"),
            "title": format!("Rule {id}"),
            "rule": format!("Do thing {id}."),
            "evidence": [],
            "seen": {"sessions": 2, "profiles": [], "first": at, "last": at},
            "status": status,
            "created": at,
            "updated": at,
        });
        for (k, v) in extra.as_object().cloned().unwrap_or_default() {
            record[k] = v;
        }
        serde_json::from_value(record).expect("a lesson record")
    }

    fn kept(id: u32, by: &str) -> Lesson {
        lesson(
            id,
            "kept",
            serde_json::json!({"kept": {
                "receipt": format!("01J00000000000000000001{id:03}"),
                "at": "2026-12-08T10:00:00Z",
                "by": by,
                "edited": false,
            }}),
        )
    }

    fn now() -> OffsetDateTime {
        datetime!(2026-12-09 09:00 UTC)
    }

    #[test]
    fn the_week_counts_split_kept_by_who_kept() {
        let all = vec![
            kept(1, "person"),
            kept(2, "agent"),
            kept(3, "auto"),
            kept(4, "auto"),
            lesson(5, "pending", serde_json::json!({})),
        ];
        let a = Activity::build(&all, None, now());
        let c = week(&a);
        assert_eq!(c.kept_by_you, 1);
        assert_eq!(c.kept_by_agent, 1);
        assert_eq!(c.kept_automatically, 2);
        assert_eq!(c.waiting, 1);
        assert_eq!(c.total(), 5);
    }

    #[test]
    fn a_range_keeps_only_the_changes_inside_it() {
        let all = vec![kept(1, "person")];
        let a = Activity::build(&all, None, now());
        assert_eq!(a.shown(7).kept.len(), 1);
        let later = Activity::build(&all, None, now() + Duration::days(40));
        assert_eq!(later.shown(7).kept.len(), 0);
        assert_eq!(later.shown(90).kept.len(), 1);
        assert!(later.older(7));
        assert!(!later.older(90));
    }

    #[test]
    fn days_group_newest_first_and_filter_by_who() {
        let all = vec![kept(1, "person"), kept(2, "agent")];
        let a = Activity::build(&all, None, now());
        let c = a.shown(7);
        let every = days(&c, Filter::All, Who::Anyone);
        assert_eq!(every.len(), 1);
        assert_eq!(every[0].rows.len(), 2);
        let agent = days(&c, Filter::Kept, Who::Agent);
        assert_eq!(agent[0].rows.len(), 1);
        assert_eq!(agent[0].rows[0].by, Some("by an agent, from your answer"));
        assert!(days(&c, Filter::Undone, Who::Anyone).is_empty());
    }

    #[test]
    fn a_day_sums_its_changes_by_kind_and_leaves_out_zeros() {
        let all = vec![
            kept(1, "person"),
            kept(2, "agent"),
            lesson(3, "dismissed", serde_json::json!({})),
        ];
        let a = Activity::build(&all, None, now());
        let every = days(&a.shown(7), Filter::All, Who::Anyone);
        assert_eq!(every.len(), 1);
        assert_eq!(every[0].summary(), "kept 2 · dismissed 1");
    }

    #[test]
    fn a_day_is_closed_under_all_and_open_under_a_filter_until_pressed() {
        let day = date!(2026 - 12 - 08);
        let mut v = View::default();
        assert!(!v.is_open(day));
        v.toggle(day);
        assert!(v.is_open(day));
        v.toggle(day);
        assert!(!v.is_open(day));
        v.filter = Filter::Kept;
        assert!(v.is_open(day));
        v.toggle(day);
        assert!(!v.is_open(day));
    }
}
