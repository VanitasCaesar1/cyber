//! What one dreaming run did, read from its report: the chunks of its window
//! and the notes it checked. Morning draws these instead of the report's raw
//! text.
//!
//! The bullets are the ones `cyber_core::dream` writes (in the dreaming
//! report). A per-note bullet in `## Inputs` begins with the chunk's window,
//! `<from> to <to> `, then the pass, then a note path that may hold spaces,
//! then `: ` and the rest.

use crate::text::visible;

/// One run's report, by meaning.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Digest {
    /// The window's chunks, `<from> to <to>: done|failed`.
    pub window: Vec<String>,
    /// The notes a per-note pass read.
    pub checked: Vec<String>,
}

/// Reads a report's `## Window` and `## Inputs` bullets.
pub fn parse(text: &str) -> Digest {
    let mut d = Digest::default();
    let mut section = "";
    let mut first_input = true;
    for line in text.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            section = h;
            continue;
        }
        let Some(bullet) = line.strip_prefix("- ") else {
            continue;
        };
        let bullet = visible(bullet);
        match section {
            "Window" if bullet != cyber_core::dream::report::DRY_RUN_LINE => {
                d.window.push(bullet);
            }
            "Inputs" => {
                // The ingest's summary is the first bullet, unless a chunk's.
                if std::mem::take(&mut first_input) && !starts_with_window(&bullet) {
                    continue;
                }
                d.checked.extend(note_of(&bullet));
            }
            _ => {}
        }
    }
    d
}

/// Whether a bullet starts with a chunk's window, `<rfc3339> to `.
fn starts_with_window(bullet: &str) -> bool {
    let mut words = bullet.split(' ');
    matches!(
        (words.next(), words.next()),
        (Some(from), Some("to")) if from.len() >= 20 && from.as_bytes()[4] == b'-' && from.contains('T')
    )
}

/// The note of `[<from> to <to> ]<pass> <note>: <rest>`, split at the last
/// `: ` because the note may hold one.
fn note_of(bullet: &str) -> Option<String> {
    let body = if starts_with_window(bullet) {
        // Drop `<from> to <to> `.
        bullet.splitn(4, ' ').nth(3)?
    } else {
        bullet
    };
    let head = &body[..body.rfind(": ")?];
    head.split_once(' ').map(|(_, note)| note.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: &str = "2026-11-07T17:23:56Z to 2026-11-08T17:23:56Z";

    #[test]
    fn a_report_reads_as_its_window_and_checked_notes() {
        let d = parse(&format!(
            "status: ok\n\n## Window\n\n- {W}: done\n\n## Inputs\n\n\
             - ingest first: indexed 3 files, skipped 5259, derived 0 sessions\n\
             - {W} consolidate: 173 sessions, 2 notes, 0 turns, 0 human-confirmed\n\
             - {W} verify notes/A long: name.md: 2 sessions, 1 notes, 172 turns, 0 human-confirmed\n\
             - {W} verify notes/B.md: 1 sessions, 1 notes, 26 turns, 0 human-confirmed\n\
             \n## Omissions\n\n- {W} verify notes/B.md: omitted: turns (622)\n"
        ));
        assert_eq!(d.window, [format!("{W}: done")]);
        // A note path may hold spaces and `: `; a pass with no note adds none.
        assert_eq!(d.checked, ["notes/A long: name.md", "notes/B.md"]);
    }

    #[test]
    fn a_dry_run_and_a_failed_run_parse() {
        let d = parse(&format!(
            "status: failed\nerror: model error\n\n## Window\n\n- {}\n- {W}: failed\n",
            cyber_core::dream::report::DRY_RUN_LINE
        ));
        assert_eq!(d.window, [format!("{W}: failed")]);
        assert_eq!(parse(""), Digest::default());
    }
}
