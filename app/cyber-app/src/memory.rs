use cyber_core::lessons::Keeper;
use rune::TextEdit;
use time::OffsetDateTime;

use crate::State;
use crate::data::{Overview, Reach, Retirement, RuleRow, Rules, repository_label};

pub const RETIRED_SHOWN: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    InUse,
    Waiting,
    Retired,
}

impl Phase {
    pub const ALL: [Phase; 3] = [Phase::InUse, Phase::Waiting, Phase::Retired];

    pub fn label(self) -> &'static str {
        match self {
            Phase::InUse => "In use",
            Phase::Waiting => "Waiting",
            Phase::Retired => "Retired",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Phase::InUse => "in-use",
            Phase::Waiting => "waiting",
            Phase::Retired => "retired",
        }
    }

    pub fn shown(self, chosen: Option<Phase>) -> bool {
        match chosen {
            Some(p) => p == self,
            None => self != Phase::Retired,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Changed,
    Sessions,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    Person,
    Repository(String),
    Workspace(String),
}

impl Place {
    pub fn key(&self) -> String {
        match self {
            Place::Person => "person".to_owned(),
            Place::Repository(k) => format!("repository/{k}"),
            Place::Workspace(n) => format!("workspace/{n}"),
        }
    }
}

pub struct Edit {
    pub id: String,
    pub text: TextEdit,
}

pub struct View {
    pub phase: Option<Phase>,
    pub place: Option<Place>,
    pub sort: Sort,
    pub query: TextEdit,
    pub selected: Option<String>,
    pub edit: Option<Edit>,
    pub copy: rune_kit::CopyButtonState,
}

impl Default for View {
    fn default() -> View {
        View {
            phase: None,
            place: None,
            sort: Sort::default(),
            query: TextEdit::default(),
            selected: None,
            edit: None,
            copy: rune_kit::CopyButtonState::new(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Entry<'a> {
    pub row: &'a RuleRow,
    pub phase: Phase,
}

fn tagged(rows: &[RuleRow], phase: Phase) -> impl Iterator<Item = Entry<'_>> {
    rows.iter().map(move |row| Entry { row, phase })
}

pub fn every(rules: &Rules) -> Vec<Entry<'_>> {
    let mut out: Vec<Entry<'_>> = tagged(&rules.kept, Phase::InUse).collect();
    out.extend(tagged(&rules.waiting, Phase::Waiting));
    out.extend(tagged(&rules.retired, Phase::Retired));
    out
}

pub fn is_empty(rules: &Rules) -> bool {
    rules.kept.is_empty() && rules.waiting.is_empty() && rules.retired.is_empty()
}

pub fn in_place(row: &RuleRow, place: &Option<Place>) -> bool {
    match place {
        None => true,
        Some(Place::Person) => row.reach == Reach::Everywhere,
        Some(Place::Repository(key)) => {
            matches!(&row.reach, Reach::Repository(k) if k == key)
                || row.places.iter().any(|p| p == key)
        }
        Some(Place::Workspace(name)) => matches!(&row.reach, Reach::Workspace(n) if n == name),
    }
}

pub fn matches_query(row: &RuleRow, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    q.is_empty() || row.title.to_lowercase().contains(&q) || row.rule.to_lowercase().contains(&q)
}

pub fn visible<'a>(rules: &'a Rules, v: &View) -> Vec<Entry<'a>> {
    let mut out: Vec<Entry<'a>> = every(rules)
        .into_iter()
        .filter(|e| e.phase.shown(v.phase))
        .filter(|e| in_place(e.row, &v.place))
        .filter(|e| matches_query(e.row, &v.query.text))
        .collect();
    match v.sort {
        Sort::Changed => out.sort_by_key(|e| std::cmp::Reverse(e.row.updated)),
        Sort::Sessions => out.sort_by_key(|e| {
            (
                std::cmp::Reverse(e.row.sessions),
                std::cmp::Reverse(e.row.updated),
            )
        }),
    }
    let mut retired = 0;
    out.retain(|e| {
        if e.phase != Phase::Retired {
            return true;
        }
        retired += 1;
        retired <= RETIRED_SHOWN
    });
    out
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub in_use: usize,
    pub waiting: usize,
    pub retired: usize,
}

impl Counts {
    pub fn of(self, phase: Phase) -> usize {
        match phase {
            Phase::InUse => self.in_use,
            Phase::Waiting => self.waiting,
            Phase::Retired => self.retired,
        }
    }

    pub fn active(self) -> usize {
        self.in_use + self.waiting
    }

    pub fn shown(self, chosen: Option<Phase>) -> usize {
        match chosen {
            Some(p) => self.of(p),
            None => self.active(),
        }
    }
}

pub fn counts(rules: &Rules, place: &Option<Place>) -> Counts {
    let n = |rows: &[RuleRow]| rows.iter().filter(|r| in_place(r, place)).count();
    Counts {
        in_use: n(&rules.kept),
        waiting: n(&rules.waiting),
        retired: n(&rules.retired),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaceCount {
    pub place: Place,
    pub label: String,
    pub count: usize,
}

pub fn places(o: &Overview, phase: Option<Phase>) -> Vec<PlaceCount> {
    let mut person = 0;
    let mut keys: Vec<(String, usize)> = Vec::new();
    let mut workspaces: Vec<(String, usize)> = Vec::new();
    let bump = |list: &mut Vec<(String, usize)>, key: &str| match list
        .iter_mut()
        .find(|(k, _)| k == key)
    {
        Some((_, n)) => *n += 1,
        None => list.push((key.to_owned(), 1)),
    };
    for e in every(&o.rules).into_iter().filter(|e| e.phase.shown(phase)) {
        let row = e.row;
        match &row.reach {
            Reach::Everywhere => person += 1,
            Reach::Workspace(name) => bump(&mut workspaces, name),
            _ => {}
        }
        if let Reach::Repository(key) = &row.reach
            && !row.places.contains(key)
        {
            bump(&mut keys, key);
        }
        for p in &row.places {
            bump(&mut keys, p);
        }
    }
    let by_count =
        |a: &(String, usize), b: &(String, usize)| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0));
    keys.sort_by(by_count);
    workspaces.sort_by(by_count);
    let mut out = Vec::new();
    if person > 0 {
        out.push(PlaceCount {
            place: Place::Person,
            label: "Everywhere".to_owned(),
            count: person,
        });
    }
    out.extend(workspaces.into_iter().map(|(name, count)| PlaceCount {
        label: name.clone(),
        place: Place::Workspace(name),
        count,
    }));
    out.extend(keys.into_iter().map(|(key, count)| PlaceCount {
        label: place_label(o, &key),
        place: Place::Repository(key),
        count,
    }));
    out
}

pub fn place_label(o: &Overview, key: &str) -> String {
    o.repositories
        .iter()
        .find(|r| r.key.as_deref() == Some(key))
        .map_or_else(|| repository_label(key), |r| r.label.clone())
}

pub fn place_words(o: &Overview, row: &RuleRow) -> String {
    match &row.reach {
        Reach::Everywhere => "Everywhere".to_owned(),
        Reach::Repository(key) => place_label(o, key),
        Reach::Workspace(name) => name.clone(),
        Reach::NoWorkspace => "Workspace not found".to_owned(),
        Reach::Unknown => "Reaches no session".to_owned(),
    }
}

pub fn reach_words(row: &RuleRow) -> Option<String> {
    match &row.reach {
        Reach::Everywhere => None,
        Reach::Repository(key) => Some(format!("Sessions in {key}")),
        Reach::Workspace(name) => Some(format!("Sessions served by {name}")),
        Reach::NoWorkspace => Some("No session until its workspace is listed again".to_owned()),
        Reach::Unknown => Some("No session, this version of Cyber can't read its scope".to_owned()),
    }
}

pub fn chosen<'a>(entries: &[Entry<'a>], v: &View) -> Option<Entry<'a>> {
    v.selected
        .as_ref()
        .and_then(|id| entries.iter().find(|e| &e.row.id == id))
        .or_else(|| entries.first())
        .copied()
}

pub fn neighbour(entries: &[Entry<'_>], id: &str) -> Option<String> {
    let at = entries.iter().position(|e| e.row.id == id)?;
    entries
        .get(at + 1)
        .or_else(|| at.checked_sub(1).and_then(|i| entries.get(i)))
        .map(|e| e.row.id.clone())
}

pub fn command(row: &RuleRow, phase: Phase) -> String {
    match phase {
        Phase::InUse | Phase::Retired => format!("cyber undo {}", row.id),
        Phase::Waiting => format!("cyber keep {}", row.id),
    }
}

pub fn keeper_words(by: Option<Keeper>) -> &'static str {
    match by {
        Some(Keeper::Auto) => "cyber",
        Some(Keeper::Agent) => "an agent",
        Some(Keeper::Person) | None => "you",
    }
}

pub fn history(row: &RuleRow) -> Vec<(String, OffsetDateTime)> {
    let mut out = vec![("Drafted".to_owned(), row.created)];
    if let Some(c) = row.checked {
        out.push((
            if c.confirmed {
                "Checked by a second model".to_owned()
            } else {
                "A second model did not confirm it".to_owned()
            },
            c.at,
        ));
    }
    if let Some(at) = row.kept_at {
        out.push((
            format!(
                "Kept by {}{}",
                keeper_words(row.kept_by),
                if row.edited { ", edited" } else { "" }
            ),
            at,
        ));
    }
    match row.retired {
        Some(Retirement::Undone) => out.push(("Undone".to_owned(), row.updated)),
        Some(Retirement::Dismissed) => out.push(("Dismissed".to_owned(), row.updated)),
        None => {}
    }
    out
}

pub fn retired_words(row: &RuleRow) -> &'static str {
    match row.retired {
        Some(Retirement::Undone) => "Undone",
        _ => "Dismissed",
    }
}

pub fn count_words(n: usize) -> String {
    format!("{n} rule{}", if n == 1 { "" } else { "s" })
}

impl State {
    pub fn open_memory(&mut self, phase: Option<Phase>) {
        self.go(crate::shell::Section::Memory);
        self.search.open = false;
        self.memory.phase = phase;
        self.memory.place = None;
        self.memory.query = TextEdit::default();
        self.memory.sort = Sort::Changed;
        self.memory.selected = None;
        self.memory.edit = None;
        self.acts.sheet = None;
    }

    pub fn open_rule(&mut self, id: &str) {
        let phase = self
            .overview()
            .and_then(|o| every(&o.rules).into_iter().find(|e| e.row.id == id))
            .map(|e| e.phase);
        self.open_memory(phase);
        self.memory.selected = Some(id.to_owned());
    }

    pub fn select_rule(&mut self, id: &str) {
        if self.memory.selected.as_deref() != Some(id) {
            self.memory.edit = None;
        }
        self.memory.selected = Some(id.to_owned());
    }

    pub fn choose_phase(&mut self, phase: Option<Phase>) {
        self.memory.phase = phase;
        self.memory.edit = None;
    }

    pub fn choose_place(&mut self, place: Option<Place>) {
        self.memory.place = place;
        self.memory.edit = None;
    }

    pub fn memory_leave(&mut self, id: &str) {
        let Some(o) = self.overview() else {
            return;
        };
        let entries = visible(&o.rules, &self.memory);
        let current = chosen(&entries, &self.memory).map(|c| c.row.id.as_str());
        if current != Some(id) {
            return;
        }
        let next = neighbour(&entries, id);
        self.memory.selected = next;
        self.memory.edit = None;
    }

    pub fn move_rule(&mut self, by: isize) -> bool {
        let Some(o) = self.overview() else {
            return false;
        };
        let entries = visible(&o.rules, &self.memory);
        if entries.is_empty() {
            return false;
        }
        let at = chosen(&entries, &self.memory)
            .and_then(|c| entries.iter().position(|e| e.row.id == c.row.id))
            .unwrap_or(0);
        let to = at.saturating_add_signed(by).min(entries.len() - 1);
        let id = entries[to].row.id.clone();
        self.select_rule(&id);
        true
    }

    pub fn start_edit(&mut self, id: &str) {
        let Some(text) = self
            .overview()
            .and_then(|o| o.rules.waiting.iter().find(|r| r.id == id))
            .map(|r| r.rule.clone())
        else {
            return;
        };
        self.memory.edit = Some(Edit {
            id: id.to_owned(),
            text: TextEdit::new(text),
        });
    }

    pub fn cancel_edit(&mut self) {
        self.memory.edit = None;
    }

    pub fn keep_edit(&mut self) {
        let Some(edit) = self.memory.edit.take() else {
            return;
        };
        let text = edit.text.text.trim().to_owned();
        if text.is_empty() {
            self.memory.edit = Some(edit);
            return;
        }
        self.keep_edited(&edit.id, &text);
    }

    pub fn memory_key(&mut self, ev: &rune::KeyEvent) -> bool {
        use rune::Key;
        if self.memory.edit.is_some() || ev.mods.cmd || ev.mods.ctrl || ev.mods.alt {
            return false;
        }
        match &ev.key {
            Key::Down => self.move_rule(1),
            Key::Up => self.move_rule(-1),
            Key::Text(t) => self.memory_letter(&t.to_lowercase()),
            _ => false,
        }
    }

    fn memory_letter(&mut self, letter: &str) -> bool {
        let Some(c) = self.overview().and_then(|o| {
            let entries = visible(&o.rules, &self.memory);
            chosen(&entries, &self.memory).map(|c| (c.row.id.clone(), c.phase))
        }) else {
            return false;
        };
        let (id, phase) = c;
        match (letter, phase) {
            ("k", Phase::Waiting) => self.keep_rule(&id),
            ("d", Phase::Waiting) => self.dismiss_rule(&id),
            ("u", Phase::InUse) => self.undo_rule(&id),
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Checked;
    use time::macros::datetime;

    fn row(id: &str, title: &str, places: &[&str], at: OffsetDateTime) -> RuleRow {
        RuleRow {
            id: id.to_owned(),
            title: title.to_owned(),
            rule: format!("{title}. More words."),
            origin: String::new(),
            places: places.iter().map(|p| (*p).to_owned()).collect(),
            note: None,
            note_root: None,
            reach: Reach::Everywhere,
            why: None,
            created: at,
            kept_at: None,
            receipt: None,
            updated: at,
            quotes: Vec::new(),
            sessions: 1,
            from_you: true,
            kept_by: None,
            edited: false,
            checked: None,
            retired: None,
        }
    }

    fn rules() -> Rules {
        let day = |d: u8| datetime!(2026-12-01 09:00 UTC) + time::Duration::days(i64::from(d));
        let mut kept_old = row("a", "Run migrations first", &["acme/api"], day(1));
        kept_old.kept_at = Some(day(1));
        kept_old.reach = Reach::Repository("acme/api".to_owned());
        let mut kept_new = row("b", "Use pnpm here", &["acme/web"], day(5));
        kept_new.kept_at = Some(day(5));
        kept_new.reach = Reach::Workspace("notes".to_owned());
        kept_new.sessions = 4;
        let waiting = row("c", "Never push to main", &[], day(3));
        let mut gone = row("d", "Old way", &["acme/api"], day(2));
        gone.retired = Some(Retirement::Dismissed);
        Rules {
            waiting: vec![waiting],
            kept: vec![kept_new, kept_old],
            retired: vec![gone],
        }
    }

    fn ids(v: &[Entry<'_>]) -> Vec<String> {
        v.iter().map(|e| e.row.id.clone()).collect()
    }

    #[test]
    fn by_default_in_use_and_waiting_show_and_retired_waits_to_be_chosen() {
        let r = rules();
        let v = View::default();
        assert_eq!(ids(&visible(&r, &v)), ["b", "c", "a"]);
        let v = View {
            phase: Some(Phase::Retired),
            ..View::default()
        };
        assert_eq!(ids(&visible(&r, &v)), ["d"]);
    }

    #[test]
    fn a_person_rule_reaches_everywhere_and_the_scope_filter_follows_each_rules_reach() {
        let r = rules();
        let v = View {
            place: Some(Place::Person),
            ..View::default()
        };
        assert_eq!(ids(&visible(&r, &v)), ["c"]);
        let v = View {
            place: Some(Place::Repository("acme/api".to_owned())),
            ..View::default()
        };
        assert_eq!(ids(&visible(&r, &v)), ["a"]);
        let v = View {
            place: Some(Place::Workspace("notes".to_owned())),
            ..View::default()
        };
        assert_eq!(ids(&visible(&r, &v)), ["b"]);
    }

    #[test]
    fn a_rule_is_labelled_with_its_reach() {
        let r = rules();
        let o = crate::scenes::overview(|_| {});
        let words: Vec<String> = [&r.kept[1], &r.kept[0], &r.waiting[0]]
            .into_iter()
            .map(|row| place_words(&o, row))
            .collect();
        assert_eq!(words, ["api", "notes", "Everywhere"]);
        assert_eq!(reach_words(&r.kept[1]).unwrap(), "Sessions in acme/api");
        assert_eq!(reach_words(&r.kept[0]).unwrap(), "Sessions served by notes");
        assert_eq!(reach_words(&r.waiting[0]), None);
        let mut lost = r.waiting[0].clone();
        lost.reach = Reach::NoWorkspace;
        assert_eq!(place_words(&o, &lost), "Workspace not found");
        assert!(reach_words(&lost).unwrap().starts_with("No session"));
    }

    #[test]
    fn the_query_matches_the_title_and_the_text_in_any_case() {
        let r = rules();
        let v = View {
            query: TextEdit::new("PNPM"),
            ..View::default()
        };
        assert_eq!(ids(&visible(&r, &v)), ["b"]);
        let v = View {
            query: TextEdit::new("more words"),
            ..View::default()
        };
        assert_eq!(visible(&r, &v).len(), 3);
    }

    #[test]
    fn sorting_by_sessions_puts_the_most_seen_rule_first() {
        let r = rules();
        let v = View {
            sort: Sort::Sessions,
            ..View::default()
        };
        assert_eq!(ids(&visible(&r, &v))[0], "b");
    }

    #[test]
    fn counts_follow_the_place_and_not_the_state_or_query() {
        let r = rules();
        let all = counts(&r, &None);
        assert_eq!((all.in_use, all.waiting, all.retired), (2, 1, 1));
        assert_eq!(all.active(), 3);
        let api = counts(&r, &Some(Place::Repository("acme/api".to_owned())));
        assert_eq!((api.in_use, api.waiting, api.retired), (1, 0, 1));
        assert_eq!(api.shown(None), 1);
        assert_eq!(api.shown(Some(Phase::Retired)), 1);
    }

    #[test]
    fn a_long_retired_list_is_cut_to_the_newest() {
        let at = datetime!(2026-12-01 09:00 UTC);
        let retired = (0..RETIRED_SHOWN + 30)
            .map(|i| {
                let mut r = row(
                    &format!("r{i}"),
                    "Old",
                    &[],
                    at + time::Duration::minutes(i as i64),
                );
                r.retired = Some(Retirement::Undone);
                r
            })
            .collect();
        let rules = Rules {
            retired,
            ..Rules::default()
        };
        let v = View {
            phase: Some(Phase::Retired),
            ..View::default()
        };
        let shown = visible(&rules, &v);
        assert_eq!(shown.len(), RETIRED_SHOWN);
        assert_eq!(shown[0].row.id, format!("r{}", RETIRED_SHOWN + 29));
    }

    #[test]
    fn the_selection_falls_back_to_the_first_row_and_leaving_picks_a_neighbour() {
        let r = rules();
        let v = View::default();
        let entries = visible(&r, &v);
        assert_eq!(
            chosen(&entries, &v).map(|e| e.row.id.clone()),
            Some("b".to_owned())
        );
        let v = View {
            selected: Some("c".to_owned()),
            ..View::default()
        };
        assert_eq!(
            chosen(&entries, &v).map(|e| e.row.id.clone()),
            Some("c".to_owned())
        );
        assert_eq!(neighbour(&entries, "c"), Some("a".to_owned()));
        assert_eq!(neighbour(&entries, "a"), Some("c".to_owned()));
        let v = View {
            selected: Some("gone".to_owned()),
            ..View::default()
        };
        assert_eq!(
            chosen(&entries, &v).map(|e| e.row.id.clone()),
            Some("b".to_owned())
        );
    }

    #[test]
    fn the_copy_command_is_the_cli_that_does_the_same() {
        let r = row("01JEX", "t", &[], datetime!(2026-12-01 09:00 UTC));
        assert_eq!(command(&r, Phase::InUse), "cyber undo 01JEX");
        assert_eq!(command(&r, Phase::Waiting), "cyber keep 01JEX");
        assert_eq!(command(&r, Phase::Retired), "cyber undo 01JEX");
    }

    #[test]
    fn history_tells_who_kept_it_and_how_it_ended() {
        let at = datetime!(2026-12-01 09:00 UTC);
        let mut r = row("a", "t", &[], at);
        r.checked = Some(Checked {
            confirmed: true,
            at: at + time::Duration::hours(1),
        });
        r.kept_at = Some(at + time::Duration::hours(2));
        r.kept_by = Some(Keeper::Person);
        r.edited = true;
        r.retired = Some(Retirement::Undone);
        r.updated = at + time::Duration::hours(3);
        let words: Vec<String> = history(&r).into_iter().map(|(w, _)| w).collect();
        assert_eq!(
            words,
            [
                "Drafted",
                "Checked by a second model",
                "Kept by you, edited",
                "Undone"
            ]
        );
    }

    #[test]
    fn a_count_names_its_unit() {
        assert_eq!(count_words(1), "1 rule");
        assert_eq!(count_words(23), "23 rules");
    }
}
