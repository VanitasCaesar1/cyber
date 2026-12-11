use cyber_core::runners::{Plan, Preset, Role};
use serde::Serialize;

use super::{agent, Agent};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Counts {
    pub rules_waiting: usize,
    pub sessions_waiting: usize,
    pub guard_important: usize,
    pub indexed: Option<String>,
    pub index_failed: Option<String>,
    pub ask: Option<Asker>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Asker {
    pub runner: String,
    pub agent: Agent,
    pub account: Option<String>,
    pub label: String,
    pub known: bool,
}

pub fn asker(plan: &Plan) -> Option<Asker> {
    plan.runner(Role::Ask).map(asker_for)
}

pub fn runners(plan: &Plan) -> Vec<Asker> {
    plan.runners.values().map(asker_for).collect()
}

fn asker_for(r: &cyber_core::runners::Runner) -> Asker {
    let a = match r.preset {
        Preset::Claude => agent("claude-code"),
        Preset::Command => {
            let program = r
                .argv
                .first()
                .map(|p| p.rsplit('/').next().unwrap_or(p).to_owned())
                .unwrap_or_else(|| r.name.clone());
            agent(&program)
        }
    };
    let account = r.account.as_ref().and_then(|p| {
        p.file_name().map(|n| {
            let n = n.to_string_lossy();
            n.trim_start_matches(".claude-")
                .trim_start_matches(".claude")
                .trim_start_matches('-')
                .to_owned()
        })
    });
    let account = account.filter(|a| !a.is_empty());
    let known = a.known();
    Asker {
        runner: r.name.clone(),
        label: format!("{} answers", a.name),
        known,
        agent: a,
        account,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cyber_core::config::Config;

    #[test]
    fn the_default_runner_is_named() {
        let cfg = Config::defaults_in(std::path::Path::new("/nonexistent/cyber"));
        let plan = cyber_core::runners::plan(&cfg).unwrap();
        let a = asker(&plan).unwrap();
        assert_eq!(a.label, "Claude Code answers");
        assert!(a.known);
    }

    #[test]
    fn a_command_is_named_by_its_program() {
        let cfg = Config {
            model_command: vec!["/opt/models/my-model".into(), "{system_prompt}".into()],
            ..Config::defaults_in(std::path::Path::new("/nonexistent/cyber"))
        };
        let plan = cyber_core::runners::plan(&cfg).unwrap();
        let a = asker(&plan).unwrap();
        assert_eq!(a.label, "my-model answers");
        assert_eq!(runners(&plan).len(), 1);
        assert!(!a.known);
    }
}
