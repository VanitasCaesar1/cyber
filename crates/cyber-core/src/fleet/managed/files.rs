use std::collections::BTreeMap;

use serde_json::Value;

use crate::hooks::{command_program, Agent, GuardAgent, J};
use crate::names;
use crate::util::{hex, sha256};

pub const PLUGIN_ROOT: &str = "/opt/cyber/claude";
pub const MARKETPLACE_NAME: &str = "cyber-fleet";
pub const PLUGIN_NAME: &str = "cyber-node";
const PIN: &str = "[features]\nhooks = true\n";

fn text(s: &str) -> J {
    J::Scalar(Value::from(s))
}

fn object(fields: Vec<(&str, J)>) -> J {
    J::Object(fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

fn render(tree: &J) -> String {
    let mut out = String::new();
    tree.write(&mut out, 0);
    out.push('\n');
    out
}

fn claude_hooks(bin: &str, timeout_ms: u64) -> J {
    let mut events: Vec<(String, J)> = Agent::ClaudeCode
        .events()
        .iter()
        .map(|&(event, sub)| {
            (
                event.to_owned(),
                J::Array(vec![Agent::ClaudeCode.entry_via(bin, sub, true)]),
            )
        })
        .collect();
    let guard = GuardAgent::ClaudeCode;
    events.push((
        guard.event().to_owned(),
        J::Array(vec![guard.entry_via(bin, timeout_ms, true, true)]),
    ));
    J::Object(events)
}

pub fn claude_drop_in(bin: &str, timeout_ms: u64) -> String {
    let source = object(vec![(
        "source",
        object(vec![
            ("source", text("directory")),
            ("path", text(PLUGIN_ROOT)),
        ]),
    )]);
    render(&object(vec![
        ("hooks", claude_hooks(bin, timeout_ms)),
        (
            "extraKnownMarketplaces",
            J::Object(vec![(MARKETPLACE_NAME.to_owned(), source)]),
        ),
        (
            "enabledPlugins",
            J::Object(vec![(
                format!("{PLUGIN_NAME}@{MARKETPLACE_NAME}"),
                J::Scalar(Value::Bool(true)),
            )]),
        ),
    ]))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaudePluginTree {
    pub marketplace: String,
    pub plugin_json: String,
    pub hooks_json: String,
}

pub fn claude_plugin_tree(bin: &str, timeout_ms: u64) -> ClaudePluginTree {
    let marketplace = object(vec![
        ("name", text(MARKETPLACE_NAME)),
        ("owner", object(vec![("name", text("Cyber"))])),
        (
            "plugins",
            J::Array(vec![object(vec![
                ("name", text(PLUGIN_NAME)),
                ("source", text(&format!("./{PLUGIN_NAME}"))),
                (
                    "description",
                    text("Cyber's start block and guard for unattended nodes."),
                ),
            ])]),
        ),
    ]);
    let plugin = object(vec![
        ("name", text(PLUGIN_NAME)),
        ("version", text("1")),
        (
            "description",
            text("Cyber's start block and guard for unattended nodes."),
        ),
    ]);
    ClaudePluginTree {
        marketplace: render(&marketplace),
        plugin_json: render(&plugin),
        hooks_json: render(&object(vec![("hooks", claude_hooks(bin, timeout_ms))])),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CodexEntries(Vec<(String, J)>);

pub fn codex_entries(bin: &str, timeout_ms: u64) -> CodexEntries {
    let mut out: Vec<(String, J)> = Agent::Codex
        .events()
        .iter()
        .map(|&(event, sub)| (event.to_owned(), Agent::Codex.entry_via(bin, sub, true)))
        .collect();
    let guard = GuardAgent::Codex;
    out.push((
        guard.event().to_owned(),
        guard.entry_via(bin, timeout_ms, false, true),
    ));
    CodexEntries(out)
}

pub fn codex_pin() -> &'static str {
    PIN
}

pub fn is_managed_ours(command: &str) -> bool {
    command_program(command).is_some_and(|program| names::is_program_path(&program))
        && command.split_whitespace().any(|word| word == "--managed")
}

fn command_of(hook: &J) -> Option<&str> {
    match hook.get("command") {
        Some(J::Scalar(Value::String(c))) => Some(c),
        _ => None,
    }
}

fn hook_is_ours(hook: &J) -> bool {
    command_of(hook).is_some_and(is_managed_ours)
}

fn group_hooks(group: &J) -> &[J] {
    match group.get("hooks") {
        Some(J::Array(hooks)) => hooks,
        _ => &[],
    }
}

fn strip_group(group: &J) -> Option<J> {
    if hook_is_ours(group) {
        return None;
    }
    let J::Object(fields) = group else {
        return Some(group.clone());
    };
    let hooks = group_hooks(group);
    if !hooks.iter().any(hook_is_ours) {
        return Some(group.clone());
    }
    let kept: Vec<J> = hooks.iter().filter(|h| !hook_is_ours(h)).cloned().collect();
    if kept.is_empty() {
        return None;
    }
    Some(J::Object(
        fields
            .iter()
            .map(|(k, v)| {
                if k == "hooks" {
                    (k.clone(), J::Array(kept.clone()))
                } else {
                    (k.clone(), v.clone())
                }
            })
            .collect(),
    ))
}

fn parse_tree(existing: &str) -> Option<Vec<(String, J)>> {
    if existing.trim().is_empty() {
        return Some(Vec::new());
    }
    match serde_json::from_str::<J>(existing).ok()? {
        J::Object(fields) => Some(fields),
        _ => None,
    }
}

fn strip_ours(top: &mut [(String, J)]) -> Option<()> {
    let Some(slot) = top.iter_mut().find(|(k, _)| k == "hooks") else {
        return Some(());
    };
    let J::Object(events) = &mut slot.1 else {
        return None;
    };
    for (_, groups) in events.iter_mut() {
        let J::Array(items) = groups else {
            continue;
        };
        if items
            .iter()
            .any(|g| hook_is_ours(g) || group_hooks(g).iter().any(hook_is_ours))
        {
            *items = items.iter().filter_map(strip_group).collect();
        }
    }
    events.retain(|(_, v)| !matches!(v, J::Array(items) if items.is_empty()));
    Some(())
}

fn finish(top: Vec<(String, J)>) -> String {
    render(&J::Object(top))
}

pub fn codex_merge(existing: &str, entries: &CodexEntries) -> Option<String> {
    let mut top = parse_tree(existing)?;
    strip_ours(&mut top)?;
    if !top.iter().any(|(k, _)| k == "hooks") {
        top.push(("hooks".to_owned(), J::Object(Vec::new())));
    }
    let J::Object(events) = &mut top.iter_mut().find(|(k, _)| k == "hooks")?.1 else {
        return None;
    };
    for (event, entry) in &entries.0 {
        match events.iter_mut().find(|(k, _)| k == event) {
            Some((_, J::Array(items))) => items.push(entry.clone()),
            Some(_) => return None,
            None => events.push((event.clone(), J::Array(vec![entry.clone()]))),
        }
    }
    Some(finish(top))
}

pub fn codex_remove(existing: &str) -> Option<String> {
    let mut top = parse_tree(existing)?;
    strip_ours(&mut top)?;
    if let Some((_, J::Object(events))) = top.iter().find(|(k, _)| k == "hooks") {
        if events.is_empty() {
            top.retain(|(k, _)| k != "hooks");
        }
    }
    if top.is_empty() {
        return Some(String::new());
    }
    Some(finish(top))
}

fn canonical(value: &Value, out: &mut String) {
    match value {
        Value::Object(map) => {
            let sorted: BTreeMap<&String, &Value> = map.iter().collect();
            out.push('{');
            for (i, (k, v)) in sorted.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String(k.clone()).to_string());
                out.push(':');
                canonical(v, out);
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for (i, v) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                canonical(v, out);
            }
            out.push(']');
        }
        other => out.push_str(&other.to_string()),
    }
}

fn ours_of(top: &[(String, J)]) -> Value {
    let mut by_event: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    if let Some((_, J::Object(events))) = top.iter().find(|(k, _)| k == "hooks") {
        for (event, groups) in events {
            let J::Array(items) = groups else {
                continue;
            };
            for group in items {
                let matcher = group.get("matcher").map(to_value);
                let mut found: Vec<&J> = group_hooks(group)
                    .iter()
                    .filter(|h| hook_is_ours(h))
                    .collect();
                if hook_is_ours(group) {
                    found.push(group);
                }
                for hook in found {
                    let mut one = serde_json::Map::new();
                    one.insert("hook".to_owned(), to_value(hook));
                    if let Some(m) = &matcher {
                        one.insert("matcher".to_owned(), m.clone());
                    }
                    by_event
                        .entry(event.clone())
                        .or_default()
                        .push(Value::Object(one));
                }
            }
        }
    }
    Value::Object(
        by_event
            .into_iter()
            .map(|(k, v)| (k, Value::Array(v)))
            .collect(),
    )
}

fn to_value(tree: &J) -> Value {
    let mut out = String::new();
    tree.write(&mut out, 0);
    serde_json::from_str(&out).unwrap_or(Value::Null)
}

pub(crate) fn codex_hash_of_text(text: &str) -> Option<String> {
    let top = parse_tree(text)?;
    Some(hash_value(&ours_of(&top)))
}

pub(crate) fn codex_hash_of_entries(entries: &CodexEntries) -> String {
    let mut events: Vec<(String, J)> = Vec::new();
    for (event, entry) in &entries.0 {
        match events.iter_mut().find(|(k, _)| k == event) {
            Some((_, J::Array(items))) => items.push(entry.clone()),
            _ => events.push((event.clone(), J::Array(vec![entry.clone()]))),
        }
    }
    let top = vec![("hooks".to_owned(), J::Object(events))];
    hash_value(&ours_of(&top))
}

fn hash_value(value: &Value) -> String {
    let mut out = String::new();
    canonical(value, &mut out);
    hash_bytes(out.as_bytes())
}

pub(crate) fn hash_bytes(bytes: &[u8]) -> String {
    hex(&sha256(bytes))
}
