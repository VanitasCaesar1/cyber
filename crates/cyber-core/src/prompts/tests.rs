use super::*;

use std::fs::File;
use std::time::SystemTime;

fn at(text: &str) -> OffsetDateTime {
    OffsetDateTime::parse(text, &time::format_description::well_known::Rfc3339).unwrap()
}

fn token() -> String {
    ["ghp_", "abcdefghijABCDEFGHIJ0123456789abcdef"].concat()
}

fn lines(home: &Path, session: &str) -> Vec<String> {
    fs::read_to_string(path(home, session))
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect()
}

#[test]
fn a_typed_prompt_is_written_as_a_json_line_with_its_time() {
    let home = tempfile::tempdir().unwrap();
    let now = at("2026-12-14T10:00:00Z");
    assert!(record(home.path(), "s1", "always use tabs here", now).unwrap());
    let got = load(home.path(), "s1", now);
    assert_eq!(
        got,
        [Entry {
            at: now,
            text: "always use tabs here".into()
        }]
    );
    let raw = lines(home.path(), "s1");
    let v: serde_json::Value = serde_json::from_str(&raw[0]).unwrap();
    assert_eq!(v["text"], "always use tabs here");
    assert_eq!(v["at"], "2026-12-14T10:00:00Z");
    assert_eq!(v.as_object().unwrap().len(), 2);
}

#[cfg(unix)]
#[test]
fn the_file_is_private_to_the_person() {
    use std::os::unix::fs::PermissionsExt as _;
    let home = tempfile::tempdir().unwrap();
    record(
        home.path(),
        "s1",
        "always use tabs here",
        at("2026-12-14T10:00:00Z"),
    )
    .unwrap();
    let mode = fs::metadata(path(home.path(), "s1"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn a_token_is_redacted_before_it_touches_disk() {
    let home = tempfile::tempdir().unwrap();
    let now = at("2026-12-14T10:00:00Z");
    let t = token();
    record(
        home.path(),
        "s1",
        &format!("deploy with {t} and remember it"),
        now,
    )
    .unwrap();
    let on_disk = fs::read_to_string(path(home.path(), "s1")).unwrap();
    assert!(!on_disk.contains(&t), "{on_disk}");
    assert!(!on_disk.contains("ghp_"), "{on_disk}");
    assert!(on_disk.contains("remember it"), "{on_disk}");
}

#[test]
fn a_secret_across_the_cut_is_redacted_before_the_cut() {
    let home = tempfile::tempdir().unwrap();
    let now = at("2026-12-14T10:00:00Z");
    let t = token();
    let lead = "x".repeat(detect::MAX_TYPED_CHARS - 10);
    record(home.path(), "s1", &format!("{lead} {t}"), now).unwrap();
    let on_disk = fs::read_to_string(path(home.path(), "s1")).unwrap();
    assert!(!on_disk.contains("ghp_"), "{on_disk}");
    let kept = &load(home.path(), "s1", now)[0].text;
    assert!(kept.chars().count() <= detect::MAX_TYPED_CHARS);
}

#[test]
fn the_21st_prompt_drops_the_first() {
    let home = tempfile::tempdir().unwrap();
    let start = at("2026-12-14T08:00:00Z");
    for n in 0..21 {
        let now = start + time::Duration::minutes(n);
        record(home.path(), "s1", &format!("prompt number {n}"), now).unwrap();
    }
    let got = load(home.path(), "s1", start + time::Duration::minutes(30));
    assert_eq!(got.len(), MAX_ENTRIES);
    assert_eq!(got[0].text, "prompt number 1");
    assert_eq!(got[19].text, "prompt number 20");
    assert_eq!(lines(home.path(), "s1").len(), MAX_ENTRIES);
}

#[test]
fn an_entry_older_than_24_hours_goes_on_the_next_write() {
    let home = tempfile::tempdir().unwrap();
    let first = at("2026-12-13T09:00:00Z");
    record(home.path(), "s1", "an old prompt", first).unwrap();
    record(
        home.path(),
        "s1",
        "a prompt from later",
        first + time::Duration::hours(23),
    )
    .unwrap();
    assert_eq!(lines(home.path(), "s1").len(), 2);
    let later = first + time::Duration::hours(25);
    assert_eq!(load(home.path(), "s1", later).len(), 1);
    record(home.path(), "s1", "a new prompt", later).unwrap();
    let raw = lines(home.path(), "s1").join("\n");
    assert!(!raw.contains("an old prompt"), "{raw}");
    assert!(raw.contains("a prompt from later"), "{raw}");
    assert!(raw.contains("a new prompt"), "{raw}");
}

#[test]
fn a_prompt_the_person_did_not_type_is_not_recorded() {
    let home = tempfile::tempdir().unwrap();
    let now = at("2026-12-14T10:00:00Z");
    for relayed in [
        "Stop hook feedback: keep going",
        "Delegated task node: build it",
        "Advisor: stop editing the lockfile",
        "<system-reminder>x</system-reminder>",
        "",
    ] {
        assert!(
            !record(home.path(), "s1", relayed, now).unwrap(),
            "{relayed}"
        );
    }
    assert!(!path(home.path(), "s1").exists());
}

#[test]
fn the_same_prompt_twice_within_ten_seconds_is_one_entry() {
    let home = tempfile::tempdir().unwrap();
    let now = at("2026-12-14T10:00:00Z");
    assert!(record(home.path(), "s1", "use tabs from now on", now).unwrap());
    assert!(!record(
        home.path(),
        "s1",
        "use tabs from now on",
        now + time::Duration::seconds(3)
    )
    .unwrap());
    assert!(record(
        home.path(),
        "s1",
        "use tabs from now on",
        now + time::Duration::seconds(30)
    )
    .unwrap());
    assert_eq!(lines(home.path(), "s1").len(), 2);
}

#[test]
fn an_unsafe_session_id_stays_inside_the_hook_state_folder() {
    let home = tempfile::tempdir().unwrap();
    let p = path(home.path(), "../../etc/passwd");
    assert_eq!(p.parent(), Some(topic::dir(home.path()).as_path()));
    assert_eq!(p.extension().unwrap(), EXTENSION);
}

#[test]
fn the_sweep_deletes_a_prompts_file_after_24_hours_and_keeps_a_young_one() {
    let home = tempfile::tempdir().unwrap();
    let real = at("2026-12-14T10:00:00Z");
    record(home.path(), "old", "an old prompt", real).unwrap();
    record(home.path(), "young", "a young prompt", real).unwrap();
    let base = SystemTime::now();
    let age = |name: &str, by: Duration| {
        File::options()
            .write(true)
            .open(path(home.path(), name))
            .unwrap()
            .set_modified(base - by)
            .unwrap();
    };
    age("old", KEEP + Duration::from_secs(60));
    age("young", KEEP - Duration::from_secs(3_600));
    let other = topic::dir(home.path()).join("s9.json");
    fs::write(&other, "{}").unwrap();
    File::options()
        .write(true)
        .open(&other)
        .unwrap()
        .set_modified(base - KEEP - Duration::from_secs(60))
        .unwrap();
    topic::sweep(home.path(), base);
    assert!(!path(home.path(), "old").exists());
    assert!(path(home.path(), "young").exists());
    assert!(other.exists());
}
