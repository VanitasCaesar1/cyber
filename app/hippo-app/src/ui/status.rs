//! Hippo's status, as words: times and the warnings agents get, explained.
//! The top bar shows `Indexed hh:mm`; Settings shows hippo's health.

use std::sync::OnceLock;

use time::macros::format_description;
use time::{OffsetDateTime, UtcOffset};

static LOCAL_OFFSET: OnceLock<UtcOffset> = OnceLock::new();

/// Reads the system's UTC offset. Call it once, at the top of `main`, before
/// any thread starts: the `time` crate refuses to read it once there are
/// several.
pub fn init_local_offset() {
    LOCAL_OFFSET.get_or_init(|| UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC));
}

/// The system's UTC offset, or UTC when it could not be read.
pub fn local_offset() -> UtcOffset {
    LOCAL_OFFSET.get().copied().unwrap_or(UtcOffset::UTC)
}

/// A time as the status bar shows it: `HH:MM` for today and `DD Mon` before,
/// in the local time zone given by `offset`.
pub fn format_when(t: OffsetDateTime, now: OffsetDateTime, offset: UtcOffset) -> String {
    hippo_view::fleet::when(t.unix_timestamp(), now, offset)
}

/// A warning line agents get (`context::warnings`), explained for a
/// person: what it means, and the command that clears it when there is one.
pub fn explain_warning(line: &str, dream_at: &str, offset: UtcOffset) -> (String, Option<String>) {
    let line = line.trim();
    if line == "warning: last dreaming run failed" {
        return (
            "The last dreaming run failed. Its report says why (⌘K D); the next nightly run tries again.".into(),
            Some("hippo doctor".into()),
        );
    }
    if line == "warning: no dreaming run recorded" {
        return (
            format!(
                "No dreaming run has finished yet: a dry run does not count. The nightly job runs at {dream_at}, or run one now."
            ),
            Some("hippo dream".into()),
        );
    }
    if let Some(at) = line.strip_prefix("warning: last dreaming success ") {
        let when = OffsetDateTime::parse(at, &time::format_description::well_known::Rfc3339)
            .ok()
            .and_then(|t| {
                t.to_offset(offset)
                    .format(format_description!(
                        "[day] [month repr:short] [hour]:[minute]"
                    ))
                    .ok()
            })
            .unwrap_or_else(|| at.to_string());
        return (
            format!(
                "The last successful dreaming run was {when}, more than 36 hours ago: the nightly job may not be running."
            ),
            Some("hippo doctor".into()),
        );
    }
    (line.trim_start_matches("warning: ").to_string(), None)
}

#[cfg(test)]
mod tests {

    #[test]
    fn each_warning_says_what_it_means_and_what_to_run() {
        let (text, cmd) =
            explain_warning("warning: no dreaming run recorded", "03:30", UtcOffset::UTC);
        assert!(
            text.contains("dry run does not count") && text.contains("03:30"),
            "{text}"
        );
        assert_eq!(cmd.as_deref(), Some("hippo dream"));
        let (text, cmd) = explain_warning(
            "warning: last dreaming success 2026-11-05T03:30:00Z",
            "03:30",
            UtcOffset::UTC,
        );
        assert!(text.contains("05 Nov 03:30"), "{text}");
        assert_eq!(cmd.as_deref(), Some("hippo doctor"));
        assert_eq!(
            explain_warning("warning: something new", "03:30", UtcOffset::UTC),
            ("something new".to_string(), None)
        );
    }
    use super::*;
    use time::macros::datetime;

    #[test]
    fn times_are_hh_mm_today_and_day_month_before() {
        let now = datetime!(2026-11-08 15:00 UTC);
        assert_eq!(
            format_when(datetime!(2026-11-08 12:40 UTC), now, UtcOffset::UTC),
            "12:40"
        );
        assert_eq!(
            format_when(datetime!(2026-11-07 23:59 UTC), now, UtcOffset::UTC),
            "Sat 23:59"
        );
    }

    #[test]
    fn the_local_day_decides_not_the_utc_day() {
        // 12:00 UTC is 21:00 on the 8th at +09:00.
        let now = datetime!(2026-11-08 12:00 UTC);
        let plus_nine = UtcOffset::from_hms(9, 0, 0).unwrap();
        // 20:00 UTC on the 7th is 05:00 on the 8th at +09:00: today.
        assert_eq!(
            format_when(datetime!(2026-11-07 20:00 UTC), now, plus_nine),
            "05:00"
        );
    }
}
