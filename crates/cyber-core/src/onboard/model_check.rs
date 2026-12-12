use crate::config::Config;
use crate::model;
use crate::runners::{self, Role};

pub struct Model {
    pub found: bool,
    pub looked_for: Vec<String>,
}

pub fn model_check(cfg: &Config) -> Model {
    model_check_on(cfg, &std::env::var("PATH").unwrap_or_default())
}

pub fn model_check_on(cfg: &Config, path: &str) -> Model {
    let programs: Vec<String> = match runners::plan(cfg) {
        Ok(plan) => [Role::Lessons, Role::Review]
            .into_iter()
            .filter_map(|role| plan.runner(role))
            .filter_map(|runner| runner.argv().first().cloned())
            .collect(),
        Err(_) => cfg.model_command.first().cloned().into_iter().collect(),
    };
    let mut looked_for: Vec<String> = Vec::new();
    for program in programs {
        if !looked_for.contains(&program) {
            looked_for.push(program);
        }
    }
    let found =
        !looked_for.is_empty() && looked_for.iter().all(|p| model::find_on(p, path).is_some());
    Model { found, looked_for }
}
