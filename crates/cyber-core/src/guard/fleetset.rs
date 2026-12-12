use std::path::PathBuf;

use super::{machine_rule_from, RuleSet, Stop, StopTarget};
use crate::fleet::apply::{manifest_path, read_copy, rule_table, CopySource};
use crate::fleet::{self, Node};
use crate::org::record::AnyRecord;
use crate::util::flatten;

#[derive(Default)]
pub(super) struct Loaded {
    pub set: RuleSet,
    pub stops: Vec<Stop>,
    pub unattended: bool,
    pub problems: Vec<String>,
    pub sources: Vec<PathBuf>,
}

pub(super) fn load(home: &std::path::Path) -> Loaded {
    let mut out = Loaded {
        sources: vec![
            manifest_path(home, CopySource::Hub),
            manifest_path(home, CopySource::Local),
            fleet::paths(home).node,
        ],
        ..Loaded::default()
    };
    match Node::read(home) {
        Ok(Some(node)) => out.unattended = !node.attended,
        Ok(None) => {}
        Err(e) => {
            out.unattended = true;
            out.problems.push(format!(
                "fleet/node.toml cannot be read ({}); the node is treated as unattended",
                flatten(&e.to_string())
            ));
        }
    }
    for source in [CopySource::Hub, CopySource::Local] {
        let manifest = match read_copy(home, source) {
            Ok(Some(manifest)) => manifest,
            Ok(None) => continue,
            Err(e) => {
                out.unattended = true;
                out.problems.push(format!(
                    "a fleet copy cannot be read ({}); the node is treated as unattended",
                    flatten(&e.to_string())
                ));
                continue;
            }
        };
        let set = fleet::Set::from_manifest(&manifest);
        for record in set.live() {
            match record {
                AnyRecord::FleetRule(r) => match machine_rule_from(rule_table(&r.body), "fleet") {
                    Ok(mut rule) => {
                        rule.name = Some(r.body.rule_id.as_str().to_owned());
                        out.set.rules.push(rule);
                    }
                    Err(why) => out.problems.push(format!(
                        "fleet rule {} cannot be used: {}",
                        r.body.rule_id.as_str(),
                        flatten(&why)
                    )),
                },
                AnyRecord::FleetStop(r) => {
                    let target = match &r.body.target {
                        fleet::records::StopTarget::Rule(t) => {
                            StopTarget::Rule(t.rule_id.as_str().to_owned())
                        }
                        fleet::records::StopTarget::Kind(t) => {
                            StopTarget::Kind(t.kind.as_str().to_owned())
                        }
                    };
                    let ends_at = r
                        .body
                        .ends_at
                        .map_or(i64::MAX, |t| t.get().unix_timestamp());
                    out.stops.push(Stop { target, ends_at });
                }
                _ => {}
            }
        }
    }
    out.set.normalise();
    out.stops.sort();
    out.stops.dedup();
    out
}
