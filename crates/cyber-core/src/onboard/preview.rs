use serde::Serialize;
use ulid::Ulid;

use crate::config::{Config, Workspace};
use crate::context::{self, PartSelection};
use crate::error::{Error, Result};
use crate::lessons::{self, Rule, SessionScope};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StartBlock {
    pub text: String,
    pub rules: Vec<Ulid>,
}

pub fn preview(cfg: &Config, ws: Option<&Workspace>) -> Result<StartBlock> {
    let session = SessionScope::new(cfg, ws, None);
    let rules = lessons::rules_view(&cfg.home, false).rules(ws, &session);
    preview_of(cfg, ws, &rules)
}

pub fn preview_rules(cfg: &Config, ids: &[Ulid]) -> Result<StartBlock> {
    let mut rules: Vec<Rule> = Vec::new();
    for id in ids {
        if rules.iter().any(|r| r.id == *id) {
            continue;
        }
        let rule = lessons::waiting_or_kept_rule(&cfg.home, *id).ok_or_else(|| {
            Error::Record(format!(
                "no waiting or kept rule {id}; keep --list lists the rules waiting and cyber lessons the rules kept"
            ))
        })?;
        rules.push(rule);
    }
    preview_of(cfg, None, &rules)
}

pub fn preview_of(cfg: &Config, ws: Option<&Workspace>, rules: &[Rule]) -> Result<StartBlock> {
    let cap = cfg.remember.rules_budget();
    let fleet = context::fleet_lessons(&cfg.home);
    let Some(ws) = ws else {
        let refs: Vec<&Rule> = rules.iter().filter(|r| r.scope.is_person()).collect();
        let (text, given) = context::rules_text_with(&refs, &fleet, cap);
        let text = if text.is_empty() { text } else { text + "\n" };
        return Ok(StartBlock { text, rules: given });
    };
    let mut compiled = context::compile(
        ws,
        None,
        None,
        None,
        None,
        ws.budget_bytes,
        PartSelection::Required,
    )?;
    let given = compiled.add_rules_with(
        rules,
        &fleet,
        context::rules_cap_with_remember(cap),
        ws.budget_bytes,
    );
    compiled.add_remember(ws.budget_bytes);
    Ok(StartBlock {
        text: compiled.text(),
        rules: given,
    })
}
