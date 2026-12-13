use serde_json::json;

use super::Resolved;
use crate::hooks::RowAgent;
use crate::skills::{hideable, ProfileCost};

pub const CODEX_INSTALLED_REASON: &str = "installed loadouts are claude code only";

pub fn launch_args(resolved: &Resolved, profile: &ProfileCost) -> Result<Vec<String>, String> {
    match resolved.agent {
        RowAgent::Codex if resolved.plugin_dir.is_some() => Err(CODEX_INSTALLED_REASON.to_owned()),
        RowAgent::Codex => codex(resolved, profile),
        _ => claude(resolved),
    }
}

fn claude(resolved: &Resolved) -> Result<Vec<String>, String> {
    let mut args = vec!["claude".to_owned()];
    if let Some(dir) = &resolved.plugin_dir {
        let dir = dir
            .to_str()
            .filter(|p| !p.chars().any(char::is_control))
            .ok_or_else(|| "a plugin path Claude Code can't take".to_owned())?;
        args.push("--plugin-dir".to_owned());
        args.push(dir.to_owned());
    }
    if resolved.hidden.is_empty() && resolved.unhide.is_empty() {
        return Ok(args);
    }
    let overrides: serde_json::Map<String, serde_json::Value> = resolved
        .hidden
        .iter()
        .map(|name| (name.clone(), json!("off")))
        .chain(
            resolved
                .unhide
                .iter()
                .map(|name| (name.clone(), json!("on"))),
        )
        .collect();
    args.push("--settings".to_owned());
    args.push(json!({ "skillOverrides": overrides }).to_string());
    Ok(args)
}

fn codex(resolved: &Resolved, profile: &ProfileCost) -> Result<Vec<String>, String> {
    let mut args = vec!["codex".to_owned()];
    if resolved.hidden.is_empty() {
        return Ok(args);
    }
    let mut entries = Vec::new();
    for name in &resolved.hidden {
        for counted in profile
            .skills
            .iter()
            .filter(|c| &c.skill.folder == name && hideable(profile.agent, &c.skill).is_ok())
        {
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
    }
    args.push("-c".to_owned());
    args.push(format!("skills.config=[{}]", entries.join(",")));
    Ok(args)
}
