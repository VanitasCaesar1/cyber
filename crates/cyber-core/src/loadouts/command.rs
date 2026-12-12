use serde_json::json;

use super::Resolved;
use crate::hooks::RowAgent;
use crate::skills::ProfileCost;

pub fn launch_args(resolved: &Resolved, profile: &ProfileCost) -> Result<Vec<String>, String> {
    match resolved.agent {
        RowAgent::Codex => codex(resolved, profile),
        _ => Ok(claude(resolved)),
    }
}

fn claude(resolved: &Resolved) -> Vec<String> {
    let mut args = vec!["claude".to_owned()];
    if resolved.hidden.is_empty() {
        return args;
    }
    let overrides: serde_json::Map<String, serde_json::Value> = resolved
        .hidden
        .iter()
        .map(|name| (name.clone(), json!("off")))
        .collect();
    args.push("--settings".to_owned());
    args.push(json!({ "skillOverrides": overrides }).to_string());
    args
}

fn codex(resolved: &Resolved, profile: &ProfileCost) -> Result<Vec<String>, String> {
    let mut args = vec!["codex".to_owned()];
    if resolved.hidden.is_empty() {
        return Ok(args);
    }
    let mut entries = Vec::new();
    for name in &resolved.hidden {
        let Some(counted) = profile.skills.iter().find(|c| &c.skill.folder == name) else {
            continue;
        };
        let path = counted
            .skill
            .path
            .to_str()
            .filter(|p| !p.chars().any(char::is_control))
            .ok_or_else(|| "a skill path Codex can't take".to_owned())?;
        entries.push(format!(
            "{{path=\"{}\",enabled=false}}",
            path.replace('\\', "\\\\").replace('"', "\\\"")
        ));
    }
    args.push("-c".to_owned());
    args.push(format!("skills.config=[{}]", entries.join(",")));
    Ok(args)
}
