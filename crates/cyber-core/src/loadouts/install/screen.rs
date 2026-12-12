use std::fmt::Write as _;
use std::io::{self, BufRead, Write};

use super::Plan;
use crate::packs::install::review_lines;
use crate::packs::review::PackReview;
use crate::packs::{escape, escape_block};

const DIFF_SHOWN: usize = 256 * 1024;

pub struct Screen {
    pub text: String,
    pub numbered: Vec<String>,
}

fn is_text(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let file = lower.rsplit('/').next().unwrap_or(&lower);
    file.ends_with(".md")
        || file.ends_with(".markdown")
        || file.ends_with(".txt")
        || file == "license"
        || file == "licence"
        || file == "copying"
}

fn one_line(text: &str) -> String {
    escape(&text.split_whitespace().collect::<Vec<_>>().join(" "))
}

fn short(hash: &str) -> String {
    hash.chars().take(12).collect()
}

pub fn file_text(plan: &Plan, path: &str) -> Option<String> {
    let bytes = plan.installed.files.get(path)?;
    let mut out = format!("--- {} ---\n", escape(path));
    out.push_str(&escape_block(&String::from_utf8_lossy(bytes)));
    if !out.ends_with('\n') {
        out.push('\n');
    }
    let _ = writeln!(out, "--- end of {} ---", escape(path));
    Some(out)
}

pub fn screen(plan: &Plan, review: &PackReview) -> Screen {
    let installed = &plan.installed;
    let name = escape(&plan.name);
    let mut out = String::new();
    let _ = writeln!(
        out,
        "loadout {name}, first-party, from cyber {}",
        crate::config::CYBER_VERSION
    );
    let _ = writeln!(out, "{}", one_line(&plan.listing.description));
    let _ = writeln!(
        out,
        "content hash {}, {} skills, listed {} for {}",
        short(&installed.hash),
        installed.skills.len(),
        escape(&plan.listing.reviewed),
        plan.listing
            .agents
            .iter()
            .map(|a| escape(a))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let _ = writeln!(
        out,
        "listing review {} {}",
        escape(&plan.listed_review.id),
        plan.listed_review.at.date()
    );
    if let Some(previous) = &plan.previous {
        match &previous.hash {
            Some(hash) => {
                let _ = writeln!(out, "an update: the installed copy is {}", short(hash));
            }
            None => {
                let _ = writeln!(
                    out,
                    "a reinstall: the installed copy has no readable receipt"
                );
            }
        }
    }

    let numbered: Vec<String> = installed.files.paths().map(str::to_owned).collect();
    let _ = writeln!(
        out,
        "\nfiles ({}, {} bytes):",
        numbered.len(),
        installed.files.total_bytes()
    );
    let width = numbered.len().to_string().len();
    for (i, path) in numbered.iter().enumerate() {
        let size = installed.files.get(path).map_or(0, <[u8]>::len);
        let _ = writeln!(
            out,
            "  {:>width$}  {}  {size} bytes",
            i + 1,
            escape(path),
            width = width
        );
    }

    let _ = writeln!(out, "\nskills ({}):", installed.skills.len());
    for skill in &installed.skills {
        let _ = writeln!(
            out,
            "  {} (instinct {})\n    {}",
            escape(&skill.name),
            escape(&skill.instinct),
            escape(&skill.description)
        );
    }

    let dropped: Vec<_> = installed
        .skills
        .iter()
        .filter(|s| !s.dropped.is_empty())
        .collect();
    if dropped.is_empty() {
        out.push_str("\nfrontmatter keys dropped: none\n");
    } else {
        out.push_str("\nfrontmatter keys dropped:\n");
        for skill in dropped {
            let keys: Vec<String> = skill.dropped.iter().map(|k| escape(k)).collect();
            let _ = writeln!(out, "  {}: {}", escape(&skill.name), keys.join(", "));
        }
    }

    if plan.findings.is_empty() {
        out.push_str("\nflagged lines: none\n");
    } else {
        let _ = writeln!(out, "\nflagged lines ({}):", plan.findings.len());
        for finding in &plan.findings {
            let _ = writeln!(
                out,
                "  {}:{}: {}",
                escape(&finding.path),
                finding.line,
                escape(&finding.what)
            );
        }
    }

    let others: Vec<&String> = numbered.iter().filter(|p| !is_text(p)).collect();
    if !others.is_empty() {
        out.push_str("\nfiles that are not Markdown or plain text, in full:\n");
        for path in others {
            out.push('\n');
            if let Some(text) = file_text(plan, path) {
                out.push_str(&text);
            }
        }
    }

    if let Some(previous) = &plan.previous {
        match &previous.diff {
            Some(diff) if diff.is_empty() => out.push_str("\nchanges: none in the files\n"),
            Some(diff) => {
                out.push_str("\nchanges from the installed copy:\n");
                let shown: String = diff.chars().take(DIFF_SHOWN).collect();
                out.push_str(&escape_block(&shown));
                if !shown.ends_with('\n') {
                    out.push('\n');
                }
                if shown.len() < diff.len() {
                    out.push_str("(the diff continues; read the files by number)\n");
                }
            }
            None => out.push_str("\nchanges: the diff could not be made (git failed)\n"),
        }
    }

    out.push('\n');
    for line in review_lines(review) {
        let _ = writeln!(out, "{line}");
    }
    Screen {
        text: out,
        numbered,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Approved,
    Declined(String),
}

pub fn approve(
    plan: &Plan,
    screen: &Screen,
    input: &mut dyn BufRead,
    out: &mut dyn Write,
) -> io::Result<Answer> {
    let name = &plan.name;
    loop {
        write!(
            out,
            "Type a file's number to read it, or type {} to install it: ",
            escape(name)
        )?;
        out.flush()?;
        let mut line = String::new();
        if input.read_line(&mut line)? == 0 {
            writeln!(out)?;
            return Ok(Answer::Declined("end of input".to_owned()));
        }
        let answer = line.trim_end_matches(['\n', '\r']);
        if answer == name {
            return Ok(Answer::Approved);
        }
        let shown = answer
            .trim()
            .parse::<usize>()
            .ok()
            .filter(|n| (1..=screen.numbered.len()).contains(n))
            .and_then(|n| file_text(plan, &screen.numbered[n - 1]));
        match shown {
            Some(text) => write!(out, "{text}")?,
            None => writeln!(
                out,
                "That is not a file's number (1 to {}) or the loadout's name.",
                screen.numbered.len()
            )?,
        }
    }
}
