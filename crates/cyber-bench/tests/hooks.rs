use std::path::Path;
use std::time::Duration;

use cyber_bench::hooks::{difference, percentile, run, summarize, Case, Options, Report, Summary};

fn ms(values: &[u64]) -> Vec<Duration> {
    values.iter().map(|v| Duration::from_millis(*v)).collect()
}

#[test]
fn percentiles_use_the_nearest_rank() {
    let hundred: Vec<Duration> = (1..=100).map(Duration::from_millis).collect();
    assert_eq!(percentile(&hundred, 50), Duration::from_millis(50));
    assert_eq!(percentile(&hundred, 99), Duration::from_millis(99));
    assert_eq!(percentile(&hundred, 100), Duration::from_millis(100));
    let three = ms(&[1, 2, 3]);
    assert_eq!(percentile(&three, 50), Duration::from_millis(2));
    assert_eq!(percentile(&three, 99), Duration::from_millis(3));
    assert_eq!(percentile(&ms(&[7]), 1), Duration::from_millis(7));
    assert_eq!(percentile(&[], 50), Duration::ZERO);
}

#[test]
fn a_summary_sorts_its_samples_first() {
    let s = summarize(&ms(&[9, 1, 5, 3, 7]));
    assert_eq!(s.n, 5);
    assert_eq!(s.min, Duration::from_millis(1));
    assert_eq!(s.p50, Duration::from_millis(5));
    assert_eq!(s.p99, Duration::from_millis(9));
    assert_eq!(s.max, Duration::from_millis(9));
    assert_eq!(s.mean, Duration::from_millis(5));
}

#[test]
fn every_case_has_its_own_key() {
    let mut keys: Vec<&str> = Case::ALL.iter().map(|c| c.key()).collect();
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), Case::ALL.len());
}

#[test]
fn it_refuses_zero_runs_and_a_missing_binary() {
    let none = run(
        Path::new("/nonexistent/cyber"),
        Options { runs: 1, warmup: 0 },
    );
    assert!(none.is_err());
    let zero = run(Path::new("/bin/sh"), Options { runs: 0, warmup: 0 });
    assert!(zero.unwrap_err().to_string().contains("--runs"));
}

#[test]
fn the_difference_is_new_minus_old() {
    let report = |p50: u64, p99: u64| Report {
        cyber_version: "cyber 1.0.0".to_owned(),
        os: "macos",
        arch: "aarch64",
        runs: 1,
        warmup: 0,
        cases: vec![(
            Case::GuardBash,
            Summary {
                n: 1,
                min: Duration::ZERO,
                p50: Duration::from_millis(p50),
                p99: Duration::from_millis(p99),
                max: Duration::ZERO,
                mean: Duration::ZERO,
            },
        )],
    };
    let text = difference(&report(5, 9), &report(4, 12));
    let row = text.lines().nth(1).unwrap();
    assert!(row.starts_with(Case::GuardBash.name()), "{text}");
    assert!(row.ends_with("+1.00     -3.00"), "{text}");
}
