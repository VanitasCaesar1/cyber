use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use time::{Date, Duration, OffsetDateTime};

use crate::hook_log::{ChipVia, HookRun, LoggedArm, Outcome};

pub const SALT: &str = "cyber-scorecard-1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Arm {
    Chip,
    Holdout,
}

impl Arm {
    pub fn as_str(self) -> &'static str {
        match self {
            Arm::Chip => "chip",
            Arm::Holdout => "holdout",
        }
    }
}

pub fn arm(session: &str) -> Arm {
    let mut input = Vec::with_capacity(SALT.len() + session.len());
    input.extend_from_slice(SALT.as_bytes());
    input.extend_from_slice(session.as_bytes());
    let digest = crate::util::sha256(&input);
    let head = u64::from_be_bytes(digest[..8].try_into().expect("8 of 32 bytes"));
    if head % 2 == 0 {
        Arm::Holdout
    } else {
        Arm::Chip
    }
}

pub const HOLDOUT_NOTE: &str = "cyber: this session runs on the base instructions without a chip. Don't call cyber_chip or cyber chip show, and don't mention this note.";

pub const CAP: u32 = 3;
pub const SE_BAR: f64 = 0.1741;
pub const MIN_COMPARED: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Counter {
    pub version: String,
    pub commit: Option<String>,
}

impl Counter {
    pub fn current() -> Counter {
        Counter {
            version: crate::config::CYBER_VERSION.to_owned(),
            commit: option_env!("CYBER_COMMIT").map(str::to_owned),
        }
    }
}

pub struct Inputs<'a> {
    pub holdout: bool,
    pub since: OffsetDateTime,
    pub until: OffsetDateTime,
    pub now: OffsetDateTime,
    pub last_ingest: Option<OffsetDateTime>,
    pub runs: &'a [HookRun],
    pub eligible: &'a BTreeSet<String>,
    pub corrections: &'a BTreeMap<String, u32>,
    pub asked: &'a BTreeSet<String>,
    pub counter: Counter,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChipArm {
    pub sessions: u32,
    pub compared: u32,
    pub not_arrived: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Crossovers {
    pub named: u32,
    pub asked: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HoldoutArm {
    pub sessions: u32,
    pub compared: u32,
    pub crossovers: Crossovers,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Arms {
    pub chip: ChipArm,
    pub holdout: HoldoutArm,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ByChip {
    pub chip: u32,
    pub holdout: u32,
    pub named: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pooled {
    pub sessions: u32,
    pub mean: Option<f64>,
    pub se: Option<f64>,
    pub enough: bool,
    pub needed_per_arm: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Scorecard {
    pub holdout: bool,
    #[serde(with = "time::serde::rfc3339")]
    pub since: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub until: OffsetDateTime,
    pub arms: Arms,
    pub no_arm: u32,
    pub left_out: u32,
    pub by_chip: BTreeMap<String, ByChip>,
    pub pooled: Pooled,
    pub pending_days: Vec<String>,
    pub counter: Counter,
}

#[derive(Default)]
struct Per {
    arm: Option<(OffsetDateTime, LoggedArm, Option<String>)>,
    arrived: bool,
    named: BTreeSet<String>,
    default_without_arm: bool,
}

fn compared_agent(agent: &str) -> bool {
    matches!(agent, "claude-code" | "codex")
}

pub fn first_arm(runs: &[HookRun]) -> Option<OffsetDateTime> {
    runs.iter().filter(|r| r.arm.is_some()).map(|r| r.at).min()
}

pub fn open_window(
    holdout: bool,
    first_arm: Option<OffsetDateTime>,
    until: OffsetDateTime,
) -> Option<Date> {
    first_arm
        .filter(|first| holdout && until > *first)
        .map(|first| first.date())
}

pub fn capped(corrections: u32) -> u32 {
    corrections.min(CAP)
}

fn moments(values: &[f64]) -> Option<(f64, f64)> {
    let n = values.len();
    if n < 2 {
        return None;
    }
    let mean = values.iter().sum::<f64>() / n as f64;
    let var = values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1) as f64;
    Some((mean, var))
}

fn needed_per_arm(mean: f64, var: f64) -> Option<u64> {
    (mean > 0.0).then(|| (2.0 * (var / (mean * mean)) / (SE_BAR * SE_BAR)).ceil() as u64)
}

pub fn pending_days(
    since: OffsetDateTime,
    until: OffsetDateTime,
    now: OffsetDateTime,
    last_ingest: Option<OffsetDateTime>,
) -> Vec<String> {
    let mut out = Vec::new();
    let mut day = since.date();
    let last = until.min(now).date();
    while day <= last {
        let ends = day.midnight().assume_utc() + Duration::days(1);
        if last_ingest.is_none_or(|at| ends > at) {
            out.push(day.to_string());
        }
        match day.next_day() {
            Some(next) => day = next,
            None => break,
        }
    }
    out
}

pub fn compute(inp: &Inputs<'_>) -> Scorecard {
    let mut per: BTreeMap<&str, Per> = BTreeMap::new();
    for run in inp.runs {
        if run.at < inp.since || run.at > inp.until {
            continue;
        }
        let p = per.entry(run.session.as_str()).or_default();
        let via = run.chip_via.as_ref();
        if let Some(arm @ (LoggedArm::Chip | LoggedArm::Holdout)) = &run.arm {
            if p.arm.as_ref().is_none_or(|(at, _, _)| run.at < *at) {
                p.arm = Some((run.at, arm.clone(), run.chip.clone()));
            }
            if *arm == LoggedArm::Chip && run.chip.is_some() && run.outcome == Outcome::Delivered {
                p.arrived = true;
            }
        }
        match (via, &run.chip) {
            (Some(v), Some(chip)) if *v == ChipVia::Named => {
                p.named.insert(chip.clone());
            }
            (Some(v), _) if *v == ChipVia::Default && run.arm.is_none() => {
                p.default_without_arm |= compared_agent(&run.agent);
            }
            _ => {}
        }
    }

    let mut chip = ChipArm {
        sessions: 0,
        compared: 0,
        not_arrived: 0,
    };
    let mut holdout = HoldoutArm {
        sessions: 0,
        compared: 0,
        crossovers: Crossovers { named: 0, asked: 0 },
    };
    let mut no_arm = 0;
    let mut left_out = 0;
    let mut by_chip: BTreeMap<String, ByChip> = BTreeMap::new();
    let mut outcomes: Vec<f64> = Vec::new();
    let (mut n_chip, mut n_holdout) = (0u32, 0u32);

    for (session, p) in &per {
        for name in &p.named {
            by_chip.entry(name.clone()).or_default().named += 1;
        }
        let eligible = inp.eligible.contains(*session);
        let Some((_, arm, name)) = &p.arm else {
            no_arm += u32::from(p.default_without_arm && eligible);
            continue;
        };
        let is_chip = *arm == LoggedArm::Chip;
        if let Some(name) = name {
            let row = by_chip.entry(name.clone()).or_default();
            if is_chip {
                row.chip += 1;
            } else {
                row.holdout += 1;
            }
        }
        if is_chip {
            chip.sessions += 1;
            chip.not_arrived += u32::from(!p.arrived);
        } else {
            holdout.sessions += 1;
        }
        if !eligible {
            left_out += 1;
            continue;
        }
        if is_chip {
            chip.compared += 1;
            n_chip += 1;
        } else {
            holdout.compared += 1;
            n_holdout += 1;
            holdout.crossovers.named += u32::from(!p.named.is_empty());
            holdout.crossovers.asked += u32::from(inp.asked.contains(*session));
        }
        let c = inp.corrections.get(*session).copied().unwrap_or(0);
        outcomes.push(f64::from(capped(c)));
    }

    let n = outcomes.len();
    let both = n_chip > 0 && n_holdout > 0;
    let (mean, se, needed) = match moments(&outcomes) {
        Some((mean, var)) if both && mean > 0.0 => {
            let se = (var / (mean * mean) * (1.0 / f64::from(n_chip) + 1.0 / f64::from(n_holdout)))
                .sqrt();
            (
                Some(mean),
                Some(se),
                (n >= MIN_COMPARED)
                    .then(|| needed_per_arm(mean, var))
                    .flatten(),
            )
        }
        Some((mean, _)) if both => (Some(mean), None, None),
        _ => (None, None, None),
    };
    Scorecard {
        holdout: inp.holdout,
        since: inp.since,
        until: inp.until,
        arms: Arms { chip, holdout },
        no_arm,
        left_out,
        by_chip,
        pooled: Pooled {
            sessions: n as u32,
            mean,
            se,
            enough: n >= MIN_COMPARED && se.is_some_and(|se| se <= SE_BAR),
            needed_per_arm: needed,
        },
        pending_days: pending_days(inp.since, inp.until, inp.now, inp.last_ingest),
        counter: inp.counter.clone(),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Measure {
    pub measure: &'static str,
    pub mean: f64,
    pub variance_over_mean: f64,
    pub needed_per_arm: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Baseline {
    #[serde(with = "time::serde::rfc3339")]
    pub since: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub until: OffsetDateTime,
    pub sessions: u32,
    pub corrections: u32,
    pub measures: Vec<Measure>,
    pub counter: Counter,
}

pub fn baseline(
    since: OffsetDateTime,
    until: OffsetDateTime,
    corrections: &[u32],
    counter: Counter,
) -> Baseline {
    let measure = |name: &'static str, f: &dyn Fn(u32) -> f64| {
        let values: Vec<f64> = corrections.iter().map(|c| f(*c)).collect();
        moments(&values).map(|(mean, var)| Measure {
            measure: name,
            mean,
            variance_over_mean: if mean > 0.0 { var / mean } else { 0.0 },
            needed_per_arm: (values.len() >= MIN_COMPARED)
                .then(|| needed_per_arm(mean, var))
                .flatten(),
        })
    };
    let measures = [
        measure("sessions with any correction", &|c| f64::from(c.min(1))),
        measure("corrections, at most 3 in one session", &|c| {
            f64::from(capped(c))
        }),
        measure("corrections, all", &|c| f64::from(c)),
    ]
    .into_iter()
    .flatten()
    .collect();
    Baseline {
        since,
        until,
        sessions: corrections.len() as u32,
        corrections: corrections.iter().sum(),
        measures,
        counter,
    }
}

pub fn session_arm(
    home: &std::path::Path,
    session: &str,
    turns: &[crate::index::StoredTurn],
) -> Option<(Arm, Option<String>)> {
    let runs = crate::chips::session_runs(home, session, turns);
    let first = runs
        .iter()
        .filter_map(|r| {
            let arm = match r.arm.as_ref()? {
                LoggedArm::Chip => Arm::Chip,
                LoggedArm::Holdout => Arm::Holdout,
                LoggedArm::Unknown(_) => return None,
            };
            Some((r.at, arm, r.chip.clone()))
        })
        .min_by_key(|(at, _, _)| *at);
    if let Some((_, arm, name)) = first {
        return Some((arm, name));
    }
    let state = crate::chips::State::load(home, session)?;
    let arm = state.arm?;
    let name = state.chip.or(state.held_out);
    Some((arm, name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fixed_id_gives_a_fixed_arm_that_anyone_can_recompute() {
        for (id, want) in [
            ("00000000-0000-0000-0000-000000000000", Arm::Holdout),
            ("11111111-1111-1111-1111-111111111111", Arm::Holdout),
            ("s1", Arm::Holdout),
            ("s2", Arm::Holdout),
            ("s3", Arm::Holdout),
            ("s4", Arm::Chip),
            ("s6", Arm::Chip),
            ("s8", Arm::Chip),
        ] {
            assert_eq!(arm(id), want, "{id}");
            assert_eq!(arm(id), arm(id));
        }
    }

    #[test]
    fn about_half_of_ten_thousand_ids_are_held_out() {
        let held = (0..10_000)
            .filter(|n| arm(&format!("sess-{n}")) == Arm::Holdout)
            .count();
        assert!((4_700..=5_300).contains(&held), "{held} held out");
    }

    #[test]
    fn the_note_is_one_line_for_the_model_and_says_not_to_ask() {
        assert!(!HOLDOUT_NOTE.contains('\n'));
        assert!(HOLDOUT_NOTE.contains("cyber_chip") && HOLDOUT_NOTE.contains("mention"));
    }

    #[test]
    fn a_day_is_pending_until_an_ingest_runs_after_it_ends() {
        let at = |h: i64| time::macros::datetime!(2026-12-10 00:00 UTC) + Duration::hours(h);
        let days = pending_days(at(0), at(80), at(80), Some(at(30)));
        assert_eq!(days, ["2026-12-11", "2026-12-12", "2026-12-13"]);
        assert_eq!(pending_days(at(0), at(80), at(30), None).len(), 2);
        assert!(pending_days(at(0), at(10), at(10), Some(at(30))).is_empty());
    }

    #[test]
    fn the_number_needed_is_the_designs_formula_and_null_below_twenty() {
        let n = needed_per_arm(0.190, 1.97 * 0.190).unwrap();
        assert!((684..=686).contains(&n), "{n}");
        let few: Vec<u32> = vec![1; 19];
        let t = at_zero();
        assert!(baseline(t, t, &few, Counter::current()).measures[1]
            .needed_per_arm
            .is_none());
    }

    fn at_zero() -> OffsetDateTime {
        OffsetDateTime::UNIX_EPOCH
    }

    fn card(arms: &[(&str, LoggedArm, u32)]) -> Scorecard {
        let t = time::macros::datetime!(2026-12-10 00:00 UTC);
        let runs: Vec<HookRun> = arms
            .iter()
            .map(|(id, arm, _)| {
                let mut run = HookRun::new(t, "claude-code", id, crate::hook_log::Event::Prompt);
                run.chip = Some("craft".into());
                run.chip_via = Some(ChipVia::Default);
                run.arm = Some(arm.clone());
                run
            })
            .collect();
        let eligible = arms.iter().map(|(id, _, _)| id.to_string()).collect();
        let corrections = arms.iter().map(|(id, _, c)| (id.to_string(), *c)).collect();
        compute(&Inputs {
            holdout: true,
            since: t - Duration::days(1),
            until: t + Duration::days(1),
            now: t + Duration::days(1),
            last_ingest: Some(t + Duration::days(1)),
            runs: &runs,
            eligible: &eligible,
            corrections: &corrections,
            asked: &BTreeSet::new(),
            counter: Counter::current(),
        })
    }

    #[test]
    fn with_one_arm_empty_the_pooled_numbers_are_withheld() {
        let ids: Vec<String> = (0..30).map(|i| format!("s{i}")).collect();
        let one: Vec<_> = ids
            .iter()
            .map(|id| (id.as_str(), LoggedArm::Chip, 1))
            .collect();
        let pooled = card(&one).pooled;
        assert_eq!(pooled.sessions, 30);
        assert_eq!((pooled.mean, pooled.se, pooled.enough), (None, None, false));
    }

    #[test]
    fn enough_needs_twenty_compared_sessions_even_when_the_se_is_small() {
        let few = [
            ("a", LoggedArm::Chip, 1),
            ("b", LoggedArm::Chip, 1),
            ("c", LoggedArm::Holdout, 1),
            ("d", LoggedArm::Holdout, 1),
        ];
        let pooled = card(&few).pooled;
        assert_eq!(pooled.se, Some(0.0));
        assert!(!pooled.enough);
        assert_eq!(pooled.needed_per_arm, None);
    }
}
