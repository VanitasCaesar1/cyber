use serde_json::Value;

use super::{mib, Plan, SOURCE};
use crate::packs::escape;

const IGNORED: [&str; 4] = ["space", "still_pointing", "hook_scan_partial", "notes"];
const SHOWN_ITEM: usize = 110;
const SHOWN_ITEMS: usize = 3;
const ID_SHOWN: usize = 12;

impl Plan {
    fn writes_value(&self) -> Value {
        let mut value = serde_json::to_value(self).unwrap_or_default();
        if let Some(fields) = value.as_object_mut() {
            for key in IGNORED {
                fields.remove(key);
            }
        }
        value
    }

    pub fn id(&self) -> String {
        let bytes = serde_json::to_vec(&self.writes_value()).unwrap_or_default();
        crate::util::hex(&crate::util::sha256(&bytes))
    }

    pub fn short_id(&self) -> String {
        self.id().chars().take(ID_SHOWN).collect()
    }

    pub fn writes_the_same_as(&self, other: &Plan) -> bool {
        self.writes_value() == other.writes_value()
    }

    pub fn is_empty(&self) -> bool {
        self.lessons_copied.is_empty()
            && self.kept_log_lines.is_empty()
            && self.guard_rules.is_empty()
            && self.sessions_copied.is_empty()
            && ![&self.chips, &self.loadouts, &self.instincts]
                .iter()
                .any(|list| list.iter().any(|n| n.action == "copied"))
            && !self.settings.iter().any(|s| s.action == "add")
    }

    pub fn differences_from(&self, earlier: &Plan) -> Vec<String> {
        let (now, before) = (self.writes_value(), earlier.writes_value());
        let (Some(now), Some(before)) = (now.as_object(), before.as_object()) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (key, new_value) in now {
            let old_value = before.get(key).unwrap_or(&Value::Null);
            if new_value == old_value {
                continue;
            }
            let (Some(new_items), Some(old_items)) = (new_value.as_array(), old_value.as_array())
            else {
                out.push(format!(
                    "{key}: was {}, is now {}",
                    shown(old_value),
                    shown(new_value)
                ));
                continue;
            };
            let added: Vec<&Value> = new_items
                .iter()
                .filter(|v| !old_items.contains(v))
                .collect();
            let gone: Vec<&Value> = old_items
                .iter()
                .filter(|v| !new_items.contains(v))
                .collect();
            for (what, items) in [
                ("new since the dry run", added),
                ("no longer planned", gone),
            ] {
                if items.is_empty() {
                    continue;
                }
                let listed: Vec<String> =
                    items.iter().take(SHOWN_ITEMS).map(|v| shown(v)).collect();
                let more = items.len().saturating_sub(SHOWN_ITEMS);
                out.push(format!(
                    "{key}: {} {what}: {}{}",
                    items.len(),
                    listed.join("; "),
                    if more > 0 {
                        format!("; and {more} more")
                    } else {
                        String::new()
                    }
                ));
            }
        }
        out
    }

    pub fn summary(&self) -> String {
        let mut out = String::new();
        let mut line = |s: String| {
            out.push_str(&s);
            out.push('\n');
        };
        line(format!(
            "Merge {} into {}",
            escape(&self.source),
            escape(&self.target)
        ));
        line(format!("Plan {}", self.short_id()));
        line(String::new());
        let dismissed = self
            .duplicates
            .iter()
            .filter(|d| d.loser_home == SOURCE)
            .count();
        line(format!(
            "  Lessons: {} copied, {dismissed} of them as dismissed duplicates; {} of the target's superseded",
            self.lessons_copied.len(),
            self.duplicates.len() - dismissed
        ));
        for c in &self.conflicts {
            line(format!(
                "    {} is kept and stays; its duplicate {} is {}. To reverse it: {}",
                c.kept, c.other, c.status, c.command
            ));
        }
        line(format!(
            "  Kept log lines: {}. Guard rules: {}.",
            self.kept_log_lines.len(),
            self.guard_rules.len()
        ));
        let copied = |list: &[super::Named]| list.iter().filter(|n| n.action == "copied").count();
        line(format!(
            "  Chips: {}. Loadouts: {}. Instincts: {}.",
            copied(&self.chips),
            copied(&self.loadouts),
            copied(&self.instincts)
        ));
        line(format!(
            "  Settings to add: {}.",
            self.settings.iter().filter(|s| s.action == "add").count()
        ));
        line(format!(
            "  Sessions to copy: {} ({} whose transcript is gone).",
            self.sessions_copied.len(),
            self.sessions_gone
        ));
        line(format!(
            "  Not merged: {} (cyber home merge --dry-run lists each with its reason).",
            self.not_merged.len()
        ));
        line(format!(
            "  Space: about {} needed, {} free.",
            mib(self.space.needed),
            self.space.free.map_or("unknown".to_owned(), mib)
        ));
        for l in self.widened_lines(&format!(
            "These rules reached only sessions that used {} and will now reach every session",
            escape(&self.source)
        )) {
            line(l);
        }
        if !self.still_pointing.is_empty() || self.hook_scan_partial {
            line(String::new());
            line(format!(
                "{} schedule(s) and hook cop(ies) will still point at the source; the merge lists them when it is done.",
                self.still_pointing.len()
            ));
        }
        out
    }
}

impl Plan {
    pub fn widened_lines(&self, title: &str) -> Vec<String> {
        if self.widened.is_empty() {
            return Vec::new();
        }
        let mut out = vec![String::new(), format!("{title} ({}):", self.widened.len())];
        for w in &self.widened {
            out.push(format!(
                "  {} {}: {}\n    take it back: {}",
                w.kind,
                w.lesson,
                escape(&w.rule),
                w.command
            ));
        }
        out
    }

    pub fn still_pointing_lines(&self, title: &str) -> Vec<String> {
        let mut out = Vec::new();
        if !self.still_pointing.is_empty() {
            out.push(String::new());
            out.push(title.to_owned());
            for p in &self.still_pointing {
                let at = if p.at.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", escape(&p.at))
                };
                let file = if p.file.is_empty() {
                    String::new()
                } else {
                    format!(" {}", escape(&p.file))
                };
                out.push(format!("  {}{file}{at}: {}", p.kind, escape(&p.command)));
            }
            if self.hook_scan_partial {
                out.push(
                    "  (the scan for hook copies stopped early; there may be more)".to_owned(),
                );
            }
        } else if self.hook_scan_partial {
            out.push(String::new());
            out.push(
                "The scan for hook copies stopped early; there may be some pinned to the source."
                    .to_owned(),
            );
        }
        out
    }
}

fn shown(value: &Value) -> String {
    crate::util::one_line(&value.to_string(), SHOWN_ITEM)
}
