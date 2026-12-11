use crate::text::visible;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Digest {
    pub window: Vec<String>,
    pub checked: Vec<String>,
}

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

fn starts_with_window(bullet: &str) -> bool {
    let mut words = bullet.split(' ');
    matches!(
        (words.next(), words.next()),
        (Some(from), Some("to")) if from.len() >= 20 && from.as_bytes()[4] == b'-' && from.contains('T')
    )
}

fn note_of(bullet: &str) -> Option<String> {
    let body = if starts_with_window(bullet) {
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
