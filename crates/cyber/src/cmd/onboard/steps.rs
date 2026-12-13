use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

use anyhow::{bail, Result};
use cyber_core::config::{self, Config, Workspace};
use cyber_core::hooks::{AgentDirs, RowAgent};
pub use cyber_core::onboard::model_check;
use cyber_core::onboard::{self, Committed, Listing, Model, Nightly, Outcome, Scheduled, Step};

type Jobs = Box<dyn Fn() -> cyber_core::error::Result<Vec<PathBuf>>>;

pub struct Ctx {
    pub home: PathBuf,
    pub user_home: Option<PathBuf>,
    pub dirs: AgentDirs,
    pub jobs: Jobs,
}

impl Ctx {
    pub fn from_env() -> Ctx {
        Ctx {
            home: config::home(),
            user_home: config::user_home(),
            dirs: AgentDirs::from_env(),
            jobs: Box::new(|| {
                crate::cmd::schedule::install_jobs(None)
                    .map_err(|e| cyber_core::error::Error::Refused(format!("{e:#}")))
            }),
        }
    }

    pub fn config(&self) -> Result<Config> {
        if self.home.join("config.toml").exists() {
            return Ok(Config::load_quiet_in(&self.home)?);
        }
        let mut cfg = Config::defaults_in(&self.home);
        for root in &mut cfg.transcript_roots {
            if let Some(path) = config::expand_tilde_in(root, self.user_home.as_deref()) {
                *root = path.to_string_lossy().into_owned();
            }
        }
        Ok(cfg)
    }

    pub fn workspace(&self, cfg: &Config) -> Result<Option<Workspace>> {
        Ok(Workspace::load_optional_read_only(cfg)?)
    }

    pub fn workspace_for_write(&self, cfg: &Config) -> Result<Option<Workspace>> {
        let ws = Workspace::load_optional(cfg)?;
        if let Some(ws) = &ws {
            ws.check_can_write()?;
        }
        Ok(ws)
    }

    pub fn note_binary(&self) {
        if let Ok((bin, _)) = cyber_core::hooks::chosen_binary(&self.home) {
            let _ = cyber_core::hooks::write_bin_path(&self.home, &bin);
        }
    }

    pub fn bin(&self) -> Option<PathBuf> {
        cyber_core::hooks::chosen_binary(&self.home)
            .ok()
            .map(|(bin, _)| bin)
    }
}

pub fn no_model_message(model: &Model) -> String {
    format!(
        "no model CLI found: cyber looked for {} on your PATH. Install Claude Code and sign in, or add another model CLI with `cyber runners add <name> --preset command --argv '[\"<program>\", \"{{system_prompt}}\"]' --domain <label> --yes`.",
        model
            .looked_for
            .iter()
            .map(|p| format!("`{p}`"))
            .collect::<Vec<_>>()
            .join(" and ")
    )
}

pub fn parse_agent(name: &str) -> std::result::Result<RowAgent, String> {
    let deliverable = onboard::deliverable();
    deliverable
        .iter()
        .copied()
        .find(|a| a.as_str() == name)
        .ok_or_else(|| {
            format!(
                "onboard does not install hooks for {name}; it delivers to {}",
                deliverable
                    .iter()
                    .map(|a| a.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })
}

pub fn parse_time(text: &str) -> Result<String> {
    let digits = |s: &str, max: u32| {
        s.len() == 2
            && s.bytes().all(|b| b.is_ascii_digit())
            && s.parse::<u32>().is_ok_and(|n| n <= max)
    };
    match text.split_once(':') {
        Some((hour, minute)) if digits(hour, 23) && digits(minute, 59) => Ok(text.to_owned()),
        _ => bail!("the time is HH:MM on a 24-hour clock, such as 03:30; found {text}"),
    }
}

pub fn schedule(ctx: &Ctx, choice: Nightly) -> Result<(Scheduled, Vec<PathBuf>)> {
    config::ensure_in(&ctx.home)?;
    let installed = RefCell::new(Vec::new());
    let scheduler = || {
        *installed.borrow_mut() = (ctx.jobs)()?;
        Ok(())
    };
    let scheduled = onboard::schedule(&ctx.home, choice, &scheduler)?;
    Ok((scheduled, installed.into_inner()))
}

pub enum Choice {
    Confirm(Vec<PathBuf>),
    Abandon,
}

pub enum Resolved {
    Abandoned,
    Committed { committed: Committed, late: bool },
}

pub fn settled(ctx: &Ctx) -> Result<()> {
    config::ensure_in(&ctx.home)?;
    onboard::reach(&ctx.home, Step::Index)?;
    Ok(())
}

pub fn resolve(
    ctx: &Ctx,
    cfg: &Config,
    listing: &Listing,
    outcome: Outcome,
    decided: Option<Choice>,
    rx: &Receiver<Choice>,
) -> Result<Resolved> {
    match outcome {
        Outcome::Abandoned => Ok(Resolved::Abandoned),
        Outcome::Complete {
            committed: Some(committed),
        } => Ok(Resolved::Committed {
            committed,
            late: false,
        }),
        Outcome::Complete { committed: None } => match decided.or_else(|| rx.recv().ok()) {
            Some(Choice::Confirm(folders)) => {
                let committed = onboard::commit(cfg, listing, &folders)?;
                settled(ctx)?;
                Ok(Resolved::Committed {
                    committed,
                    late: true,
                })
            }
            Some(Choice::Abandon) | None => {
                onboard::abandon(&ctx.home)?;
                Ok(Resolved::Abandoned)
            }
        },
    }
}

pub fn agent_label(tool: &str) -> &str {
    match tool {
        "claude-code" => "Claude Code",
        "codex" => "Codex",
        "dsh" => "DeepSeek Harness",
        "opencode" => "OpenCode",
        "muse" => "Muse Code",
        "command-code" => "Command Code",
        "cursor" => "Cursor",
        "gemini" => "Gemini CLI",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_two_digits_each_on_a_24_hour_clock() {
        assert_eq!(parse_time("03:30").unwrap(), "03:30");
        assert_eq!(parse_time("23:59").unwrap(), "23:59");
        for bad in [
            "3:30", "24:00", "03:60", "0330", "03:3", "ab:cd", "", "03:30:00",
        ] {
            assert!(parse_time(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn an_agent_is_one_onboard_delivers_hooks_to() {
        assert_eq!(parse_agent("claude-code").unwrap(), RowAgent::ClaudeCode);
        assert_eq!(parse_agent("cursor").unwrap(), RowAgent::Cursor);
        for name in ["emacs", "opencode", "dsh", "muse", "command-code"] {
            let err = parse_agent(name).unwrap_err();
            assert!(
                err.contains(name) && err.contains("claude-code") && err.contains("gemini"),
                "{err}"
            );
        }
    }
}
