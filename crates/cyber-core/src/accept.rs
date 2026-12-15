use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::{parse_version, Config, Workspace};
use crate::error::{Error, Result};

pub const FIRST_VERSION: &str = "0.6.0";

pub const DEFAULT_TIMEOUT_MS: u64 = 2000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fail {
    #[default]
    Open,
    Closed,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Inbox {
    #[default]
    Local,
    Shared,
}

impl fmt::Display for Fail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Fail::Open => "open",
            Fail::Closed => "closed",
        })
    }
}

impl fmt::Display for Inbox {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Inbox::Local => "local",
            Inbox::Shared => "shared",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Values {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guard_note: Option<String>,
    #[serde(default)]
    pub guard_fail: Fail,
    #[serde(default = "default_timeout")]
    pub guard_timeout_ms: u64,
    #[serde(default)]
    pub team_inbox: Inbox,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_cyber_version: Option<String>,
}

fn default_timeout() -> u64 {
    DEFAULT_TIMEOUT_MS
}

impl Default for Values {
    fn default() -> Values {
        Values {
            guard_note: None,
            guard_fail: Fail::Open,
            guard_timeout_ms: DEFAULT_TIMEOUT_MS,
            team_inbox: Inbox::Local,
            min_cyber_version: None,
        }
    }
}

impl Values {
    pub fn of(ws: &Workspace) -> Values {
        Values {
            guard_note: ws
                .guard_note
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned()),
            guard_fail: ws.guard.fail.unwrap_or_default(),
            guard_timeout_ms: ws.guard.timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS),
            team_inbox: ws.team.inbox.unwrap_or_default(),
            min_cyber_version: ws.min_cyber_version.clone(),
        }
    }

    fn apply_to(&self, ws: &mut Workspace) {
        ws.guard_note = self.guard_note.as_ref().map(PathBuf::from);
        ws.guard.fail = Some(self.guard_fail);
        ws.guard.timeout_ms = Some(self.guard_timeout_ms);
        ws.team.inbox = Some(self.team_inbox);
        ws.min_cyber_version = self.min_cyber_version.clone();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    GuardNote,
    GuardFail,
    GuardTimeout,
    TeamInbox,
    MinCyberVersion,
}

impl Setting {
    pub const ALL: [Setting; 5] = [
        Setting::GuardNote,
        Setting::GuardFail,
        Setting::GuardTimeout,
        Setting::TeamInbox,
        Setting::MinCyberVersion,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Setting::GuardNote => "guard_note",
            Setting::GuardFail => "[guard] fail",
            Setting::GuardTimeout => "[guard] timeout_ms",
            Setting::TeamInbox => "[team] inbox",
            Setting::MinCyberVersion => "min_cyber_version",
        }
    }

    pub fn show(self, v: &Values) -> String {
        match self {
            Setting::GuardNote => v
                .guard_note
                .clone()
                .unwrap_or_else(|| "(default)".to_owned()),
            Setting::GuardFail => v.guard_fail.to_string(),
            Setting::GuardTimeout => v.guard_timeout_ms.to_string(),
            Setting::TeamInbox => v.team_inbox.to_string(),
            Setting::MinCyberVersion => v
                .min_cyber_version
                .clone()
                .unwrap_or_else(|| "(none)".to_owned()),
        }
    }

    pub fn direction(self, from: &Values, to: &Values) -> Direction {
        match self {
            Setting::GuardNote => same_or_looser(from.guard_note == to.guard_note),
            Setting::GuardTimeout => same_or_looser(from.guard_timeout_ms == to.guard_timeout_ms),
            Setting::GuardFail => match (from.guard_fail, to.guard_fail) {
                (a, b) if a == b => Direction::Same,
                (Fail::Open, Fail::Closed) => Direction::Tighter,
                _ => Direction::Looser,
            },
            Setting::TeamInbox => match (from.team_inbox, to.team_inbox) {
                (a, b) if a == b => Direction::Same,
                (Inbox::Shared, Inbox::Local) => Direction::Tighter,
                _ => Direction::Looser,
            },
            Setting::MinCyberVersion => {
                let rank = |v: &Option<String>| match v {
                    None => (0, (0, 0, 0)),
                    Some(text) => match parse_version(text) {
                        Some(version) => (1, version),
                        None => (2, (0, 0, 0)),
                    },
                };
                let (a, b) = (rank(&from.min_cyber_version), rank(&to.min_cyber_version));
                if from.min_cyber_version == to.min_cyber_version || a == b {
                    Direction::Same
                } else if b > a {
                    Direction::Tighter
                } else {
                    Direction::Looser
                }
            }
        }
    }

    fn take(self, from: &Values, into: &mut Values) {
        match self {
            Setting::GuardNote => into.guard_note.clone_from(&from.guard_note),
            Setting::GuardFail => into.guard_fail = from.guard_fail,
            Setting::GuardTimeout => into.guard_timeout_ms = from.guard_timeout_ms,
            Setting::TeamInbox => into.team_inbox = from.team_inbox,
            Setting::MinCyberVersion => into.min_cyber_version.clone_from(&from.min_cyber_version),
        }
    }
}

fn same_or_looser(same: bool) -> Direction {
    if same {
        Direction::Same
    } else {
        Direction::Looser
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Same,
    Tighter,
    Looser,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Waiting {
    pub setting: String,
    pub in_force: String,
    pub in_file: String,
}

impl fmt::Display for Waiting {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: {} in force, {} in the file",
            self.setting, self.in_force, self.in_file
        )
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Accepted {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guard_rules: Option<String>,
    #[serde(default)]
    pub settings: Values,
}

const HEADER: &str = "# The security settings this machine accepted for one workspace (docs/designs/common.md, rule 3).\n# Written by cyber. A loosening in cyber.toml waits until `cyber accept`; do not edit this file.\n\n";

pub fn dir(home: &Path) -> PathBuf {
    home.join("accepted")
}

pub fn path(home: &Path, key: &str) -> PathBuf {
    dir(home).join(format!("{key}.toml"))
}

pub fn key(ws: Option<&Workspace>) -> String {
    match ws {
        None => "machine".to_owned(),
        Some(ws) => match ws.workspace_id.as_deref().filter(|id| valid_id(id)) {
            Some(id) => id.to_owned(),
            None => path_key(&ws.root),
        },
    }
}

pub(crate) fn key_at(root: &Path) -> String {
    match crate::config::workspace_id_of(root).filter(|id| valid_id(id)) {
        Some(id) => id,
        None => path_key(root),
    }
}

fn path_key(root: &Path) -> String {
    let digest = crate::util::sha256(root.to_string_lossy().as_bytes());
    format!("path-{}", &crate::util::hex(&digest)[..16])
}

pub fn valid_id(id: &str) -> bool {
    id.len() == 26 && id.parse::<ulid::Ulid>().is_ok()
}

pub fn load(home: &Path, key: &str) -> Result<Option<Accepted>> {
    let file = path(home, key);
    match std::fs::read_to_string(&file) {
        Ok(text) => toml::from_str(&text)
            .map(Some)
            .map_err(|e| Error::Refused(format!("{} does not parse: {e}", file.display()))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::io_at(&file, e)),
    }
}

pub fn store(home: &Path, key: &str, accepted: &Accepted) -> Result<()> {
    crate::perms::create_private_dir(&dir(home))?;
    let body = toml::to_string(accepted)
        .map_err(|e| Error::Refused(format!("accepted settings do not serialise: {e}")))?;
    crate::util::write_atomic(&path(home, key), format!("{HEADER}{body}").as_bytes())
}

fn load_for(home: &Path, ws: &Workspace, migrate: bool) -> Accepted {
    let key = key(Some(ws));
    if let Ok(Some(found)) = load(home, &key) {
        return found;
    }
    let old = path_key(&ws.root);
    if old != key {
        if let Ok(Some(found)) = load(home, &old) {
            if migrate && std::fs::rename(path(home, &old), path(home, &key)).is_err() {
                let _ = store(home, &key, &found);
            }
            return found;
        }
    }
    Accepted::default()
}

pub fn resolve(accepted: &Values, file: &Values) -> (Values, Vec<Waiting>) {
    let mut in_force = accepted.clone();
    let mut waiting = Vec::new();
    for setting in Setting::ALL {
        match setting.direction(accepted, file) {
            Direction::Same | Direction::Tighter => setting.take(file, &mut in_force),
            Direction::Looser => waiting.push(Waiting {
                setting: setting.name().to_owned(),
                in_force: setting.show(accepted),
                in_file: setting.show(file),
            }),
        }
    }
    (in_force, waiting)
}

pub fn apply(home: &Path, ws: &mut Workspace) {
    apply_with(home, ws, true);
}

pub fn apply_read_only(home: &Path, ws: &mut Workspace) {
    apply_with(home, ws, false);
}

fn apply_with(home: &Path, ws: &mut Workspace, write: bool) {
    let mut accepted = load_for(home, ws, write);
    let file = Values::of(ws);
    let (in_force, waiting) = resolve(&accepted.settings, &file);
    if write && in_force != accepted.settings {
        accepted.settings = in_force.clone();
        let _ = store(home, &key(Some(ws)), &accepted);
    }
    in_force.apply_to(ws);
    ws.file_values = Some(file);
    ws.waiting = waiting;
}

pub fn accept_settings(home: &Path, ws: &Workspace) -> Result<()> {
    let key = key(Some(ws));
    let mut accepted = load(home, &key).ok().flatten().unwrap_or_default();
    accepted.settings = ws.file_values.clone().unwrap_or_else(|| Values::of(ws));
    store(home, &key, &accepted)
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Pending {
    pub settings: Vec<Waiting>,
    pub guard: Vec<String>,
}

impl Pending {
    pub fn is_empty(&self) -> bool {
        self.settings.is_empty() && self.guard.is_empty()
    }
}

pub fn pending(cfg: &Config, ws: Option<&Workspace>) -> Result<Pending> {
    load(&cfg.home, &key(ws))?;
    Ok(Pending {
        settings: ws.map(|w| w.waiting.clone()).unwrap_or_default(),
        guard: crate::guard::waiting(cfg, ws)?,
    })
}

pub fn accept_all(cfg: &Config, ws: Option<&Workspace>) -> Result<()> {
    if let Some(ws) = ws {
        accept_settings(&cfg.home, ws)?;
    }
    let reloaded = match ws {
        Some(_) => Workspace::load_optional(cfg)?,
        None => None,
    };
    crate::guard::accept(cfg, reloaded.as_ref())?;
    Ok(())
}

pub const AGENT_MARKERS: [(&str, &str); 12] = [
    ("CLAUDECODE", "Claude Code"),
    ("CLAUDE_CODE_ENTRYPOINT", "Claude Code"),
    ("CODEX_SANDBOX", "Codex"),
    ("CODEX_THREAD_ID", "Codex"),
    ("OPENCODE", "OpenCode"),
    ("OPENCODE_SESSION_ID", "OpenCode"),
    ("AI_AGENT", "an agent (AI_AGENT)"),
    ("AGENT", "an agent (AGENT)"),
    ("GEMINI_CLI", "Gemini CLI"),
    ("CURSOR_AGENT", "Cursor"),
    ("COPILOT_CLI", "GitHub Copilot CLI"),
    ("JUNIE_DATA", "Junie"),
];

pub fn agent_marker(get: impl Fn(&str) -> Option<String>) -> Option<(&'static str, &'static str)> {
    AGENT_MARKERS
        .iter()
        .find(|(name, _)| get(name).is_some_and(|v| !v.is_empty()))
        .copied()
}

pub fn person_refusal(command: &str) -> Option<String> {
    use std::io::IsTerminal as _;
    if let Some((var, agent)) = agent_marker(|name| std::env::var(name).ok()) {
        return Some(format!(
            "{command} is for the person, not an agent: {var} is set, so {agent} is running this. Run it yourself in a terminal."
        ));
    }
    if !(std::io::stdin().is_terminal() && std::io::stdout().is_terminal()) {
        return Some(format!(
            "{command} asks a question and needs a terminal on stdin and stdout; run it yourself in a terminal."
        ));
    }
    None
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    ChipsOn,
    ChipWrite {
        name: String,
        after_sha256: String,
    },
    ChipUndo {
        name: String,
        record_sha256: String,
    },
    SkillSet {
        agent: crate::hooks::RowAgent,
        profile: String,
        name: String,
        value: crate::skills::SkillValue,
    },
    SkillUndo {
        agent: crate::hooks::RowAgent,
        profile: String,
        skill: String,
        before: Option<crate::skills::SkillValue>,
        after: Option<crate::skills::SkillValue>,
    },
    LoadoutInstall {
        name: String,
        hash: String,
    },
    LoadoutRemove {
        name: String,
    },
    LoadoutApply {
        agent: crate::hooks::RowAgent,
        profile: String,
        loadout: String,
        hash: String,
    },
    LoadoutUndo {
        agent: crate::hooks::RowAgent,
        profile: String,
        loadout: String,
        record_sha256: String,
    },
    FleetMark {
        content_key: String,
        answer: crate::fleet::marks::FleetAnswer,
    },
    HomeMerge {
        source: std::path::PathBuf,
        plan_sha256: String,
    },
    HomeMergeUndo {
        merge_id: String,
    },
}

impl Action {
    fn command(&self) -> &'static str {
        match self {
            Action::ChipsOn => "cyber chip on",
            Action::ChipWrite { .. } => "cyber chip write",
            Action::ChipUndo { .. } => "cyber chip undo",
            Action::SkillSet { .. } => "cyber skills set",
            Action::SkillUndo { .. } => "cyber skills undo",
            Action::LoadoutInstall { .. } => "cyber add",
            Action::LoadoutRemove { .. } => "cyber loadout remove",
            Action::LoadoutApply { .. } => "cyber loadout apply",
            Action::LoadoutUndo { .. } => "cyber loadout apply --undo",
            Action::FleetMark { .. } => "cyber fleet mark",
            Action::HomeMerge { .. } | Action::HomeMergeUndo { .. } => "cyber home merge",
        }
    }
}

#[derive(Debug)]
pub struct PersonConfirmed {
    action: Action,
    via: crate::person_log::Via,
}

impl PersonConfirmed {
    pub fn terminal_yes(action: Action) -> std::result::Result<PersonConfirmed, String> {
        if let Some(why) = person_refusal(action.command()) {
            return Err(why);
        }
        Ok(PersonConfirmed {
            action,
            via: crate::person_log::Via::Cli,
        })
    }

    pub fn sheet(
        action: Action,
        agent_at_start: Option<(&'static str, &'static str)>,
        headless: bool,
    ) -> std::result::Result<PersonConfirmed, String> {
        let command = action.command();
        if let Some((var, agent)) = agent_at_start {
            return Err(format!(
                "{command} is for the person, not an agent: {var} was set when the app started, so {agent} started it. Open the app yourself."
            ));
        }
        if headless {
            return Err(format!(
                "{command} is for the person: this app is running without a window, so nobody can confirm."
            ));
        }
        Ok(PersonConfirmed {
            action,
            via: crate::person_log::Via::App,
        })
    }

    pub fn action(&self) -> &Action {
        &self.action
    }

    pub(crate) fn via(&self) -> crate::person_log::Via {
        self.via
    }

    #[cfg(test)]
    pub(crate) fn for_test(action: Action) -> PersonConfirmed {
        PersonConfirmed {
            action,
            via: crate::person_log::Via::Cli,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v() -> Values {
        Values::default()
    }

    fn callers(call: &str, roots: &[&str]) -> Vec<String> {
        let top = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let top = top.canonicalize().unwrap();
        let mut found = Vec::new();
        let mut stack: Vec<_> = roots.iter().map(|r| top.join(r)).collect();
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|e| e == "rs")
                    && !path.ends_with("cyber-core/src/accept.rs")
                {
                    let text = std::fs::read_to_string(&path).unwrap();
                    for _ in 0..text.matches(call).count() {
                        let rel = path.strip_prefix(&top).unwrap();
                        found.push(rel.to_string_lossy().replace('\\', "/"));
                    }
                }
            }
        }
        found.sort();
        found
    }

    #[test]
    fn the_proof_has_only_its_named_callers() {
        let call = concat!("PersonConfirmed::terminal", "_yes(");
        assert_eq!(
            callers(call, &["crates"]),
            [
                "crates/cyber/src/cmd/add_loadout.rs",
                "crates/cyber/src/cmd/chip.rs",
                "crates/cyber/src/cmd/chip.rs",
                "crates/cyber/src/cmd/chip.rs",
                "crates/cyber/src/cmd/fleet_admin.rs",
                "crates/cyber/src/cmd/home.rs",
                "crates/cyber/src/cmd/home.rs",
                "crates/cyber/src/cmd/lessons.rs",
                "crates/cyber/src/cmd/loadout.rs",
                "crates/cyber/src/cmd/loadout.rs",
                "crates/cyber/src/cmd/loadout.rs",
                "crates/cyber/src/cmd/skills.rs",
                "crates/cyber/src/cmd/skills.rs"
            ],
            "PersonConfirmed::terminal_yes callers"
        );
    }

    #[test]
    fn the_sheet_proof_has_only_its_named_callers() {
        let call = concat!("PersonConfirmed::", "sheet(");
        assert_eq!(
            callers(
                call,
                &["crates", "app/cyber-app/src", "app/cyber-app/tests"]
            ),
            [
                "app/cyber-app/src/fleet_edit.rs",
                "app/cyber-app/src/loadout_edit.rs",
                "app/cyber-app/src/loadout_edit.rs",
                "app/cyber-app/src/loadout_edit.rs",
                "app/cyber-app/src/skill_edit.rs",
                "app/cyber-app/src/skill_edit.rs"
            ],
            "PersonConfirmed::sheet callers"
        );
    }

    #[test]
    fn the_sheet_proof_is_refused_under_an_agent_marker_and_without_a_window() {
        let action = || Action::ChipWrite {
            name: "craft".into(),
            after_sha256: "0".repeat(64),
        };
        let why = PersonConfirmed::sheet(action(), Some(("CLAUDECODE", "Claude Code")), false)
            .unwrap_err();
        assert!(
            why.starts_with("cyber chip write is for the person"),
            "{why}"
        );
        assert!(why.contains("CLAUDECODE"), "{why}");
        let why = PersonConfirmed::sheet(action(), None, true).unwrap_err();
        assert!(why.contains("without a window"), "{why}");
        let ok = PersonConfirmed::sheet(action(), None, false).unwrap();
        assert_eq!(ok.via(), crate::person_log::Via::App);
        assert_eq!(*ok.action(), action());
    }

    #[test]
    fn a_proof_without_a_terminal_or_under_an_agent_marker_is_refused() {
        let action = Action::ChipWrite {
            name: "craft".into(),
            after_sha256: "0".repeat(64),
        };
        let why = PersonConfirmed::terminal_yes(action).unwrap_err();
        assert!(why.starts_with("cyber chip write "), "{why}");
        let undo = Action::ChipUndo {
            name: "craft".into(),
            record_sha256: "0".repeat(64),
        };
        let why = PersonConfirmed::terminal_yes(undo).unwrap_err();
        assert!(why.starts_with("cyber chip undo "), "{why}");
        let why = PersonConfirmed::terminal_yes(Action::ChipsOn).unwrap_err();
        assert!(why.starts_with("cyber chip on "), "{why}");
        let set = Action::SkillSet {
            agent: crate::hooks::RowAgent::ClaudeCode,
            profile: "default".into(),
            name: "design".into(),
            value: crate::skills::SkillValue::Off,
        };
        let why = PersonConfirmed::terminal_yes(set).unwrap_err();
        assert!(why.starts_with("cyber skills set "), "{why}");
        let undo = Action::SkillUndo {
            agent: crate::hooks::RowAgent::ClaudeCode,
            profile: "default".into(),
            skill: "design".into(),
            before: None,
            after: Some(crate::skills::SkillValue::Off),
        };
        let why = PersonConfirmed::terminal_yes(undo).unwrap_err();
        assert!(why.starts_with("cyber skills undo "), "{why}");
        let install = Action::LoadoutInstall {
            name: "web".into(),
            hash: "0".repeat(64),
        };
        let why = PersonConfirmed::terminal_yes(install).unwrap_err();
        assert!(why.starts_with("cyber add "), "{why}");
        let remove = Action::LoadoutRemove { name: "web".into() };
        let why = PersonConfirmed::terminal_yes(remove).unwrap_err();
        assert!(why.starts_with("cyber loadout remove "), "{why}");
        let apply = Action::LoadoutApply {
            agent: crate::hooks::RowAgent::ClaudeCode,
            profile: "work".into(),
            loadout: "web".into(),
            hash: "0".repeat(64),
        };
        let why = PersonConfirmed::terminal_yes(apply).unwrap_err();
        assert!(why.starts_with("cyber loadout apply "), "{why}");
        let undo = Action::LoadoutUndo {
            agent: crate::hooks::RowAgent::ClaudeCode,
            profile: "work".into(),
            loadout: "web".into(),
            record_sha256: "0".repeat(64),
        };
        let why = PersonConfirmed::terminal_yes(undo).unwrap_err();
        assert!(why.starts_with("cyber loadout apply --undo "), "{why}");
        let mark = Action::FleetMark {
            content_key: "lesson:01J000000000000000000000A1".into(),
            answer: crate::fleet::marks::FleetAnswer::Fleet,
        };
        let why = PersonConfirmed::terminal_yes(mark).unwrap_err();
        assert!(why.starts_with("cyber fleet mark "), "{why}");
    }

    #[test]
    fn guard_note_waits_on_any_change() {
        let set = Values {
            guard_note: Some("notes/Rules.md".into()),
            ..v()
        };
        assert_eq!(Setting::GuardNote.direction(&v(), &set), Direction::Looser);
        assert_eq!(Setting::GuardNote.direction(&set, &v()), Direction::Looser);
        assert_eq!(Setting::GuardNote.direction(&set, &set), Direction::Same);
        let (in_force, waiting) = resolve(&v(), &set);
        assert_eq!(in_force.guard_note, None);
        assert_eq!(waiting[0].setting, "guard_note");
    }

    #[test]
    fn fail_closed_applies_at_once_and_open_waits() {
        let closed = Values {
            guard_fail: Fail::Closed,
            ..v()
        };
        let (in_force, waiting) = resolve(&v(), &closed);
        assert_eq!(in_force.guard_fail, Fail::Closed);
        assert!(waiting.is_empty());
        let (in_force, waiting) = resolve(&closed, &v());
        assert_eq!(in_force.guard_fail, Fail::Closed);
        assert_eq!(waiting[0].setting, "[guard] fail");
        assert_eq!(waiting[0].in_force, "closed");
        assert_eq!(waiting[0].in_file, "open");
    }

    #[test]
    fn timeout_waits_on_any_change() {
        for ms in [500, 60_000] {
            let file = Values {
                guard_timeout_ms: ms,
                ..v()
            };
            let (in_force, waiting) = resolve(&v(), &file);
            assert_eq!(in_force.guard_timeout_ms, DEFAULT_TIMEOUT_MS);
            assert_eq!(waiting.len(), 1);
        }
    }

    #[test]
    fn shared_inbox_waits_and_local_applies_at_once() {
        let shared = Values {
            team_inbox: Inbox::Shared,
            ..v()
        };
        let (in_force, waiting) = resolve(&v(), &shared);
        assert_eq!(in_force.team_inbox, Inbox::Local);
        assert_eq!(waiting[0].setting, "[team] inbox");
        let (in_force, waiting) = resolve(&shared, &v());
        assert_eq!(in_force.team_inbox, Inbox::Local);
        assert!(waiting.is_empty());
    }

    #[test]
    fn a_raised_floor_applies_and_a_lowered_one_waits() {
        let at = |s: &str| Values {
            min_cyber_version: Some(s.into()),
            ..v()
        };
        let (in_force, waiting) = resolve(&at("0.5.0"), &at("0.6.0"));
        assert_eq!(in_force.min_cyber_version.as_deref(), Some("0.6.0"));
        assert!(waiting.is_empty());
        let (in_force, waiting) = resolve(&at("0.6.0"), &at("0.5.0"));
        assert_eq!(in_force.min_cyber_version.as_deref(), Some("0.6.0"));
        assert_eq!(waiting[0].setting, "min_cyber_version");
        assert_eq!(resolve(&at("0.6.0"), &v()).1.len(), 1);
        assert!(resolve(&v(), &at("soon")).1.is_empty());
        assert_eq!(resolve(&at("soon"), &at("9.0.0")).1.len(), 1);
        assert!(resolve(&at("0.6.0"), &at("v0.6.0")).1.is_empty());
    }

    #[test]
    fn a_mixed_change_takes_the_tighter_parts_and_waits_on_the_rest() {
        let file = Values {
            guard_fail: Fail::Closed,
            team_inbox: Inbox::Shared,
            min_cyber_version: Some("0.6.0".into()),
            ..v()
        };
        let (in_force, waiting) = resolve(&v(), &file);
        assert_eq!(in_force.guard_fail, Fail::Closed);
        assert_eq!(in_force.min_cyber_version.as_deref(), Some("0.6.0"));
        assert_eq!(in_force.team_inbox, Inbox::Local);
        let names: Vec<&str> = waiting.iter().map(|w| w.setting.as_str()).collect();
        assert_eq!(names, ["[team] inbox"]);
    }

    #[test]
    fn the_accepted_file_round_trips_and_is_private() {
        let home = tempfile::tempdir().unwrap();
        let accepted = Accepted {
            guard_rules: Some("ab".repeat(32)),
            settings: Values {
                team_inbox: Inbox::Shared,
                ..v()
            },
        };
        store(home.path(), "01JC7Q0000000000000000000A", &accepted).unwrap();
        let back = load(home.path(), "01JC7Q0000000000000000000A").unwrap();
        assert_eq!(back, Some(accepted));
        #[cfg(unix)]
        {
            let file = path(home.path(), "01JC7Q0000000000000000000A");
            assert_eq!(crate::perms::mode(&file), Some(0o600));
            assert_eq!(crate::perms::mode(&dir(home.path())), Some(0o700));
        }
        assert_eq!(load(home.path(), "missing").unwrap(), None);
    }

    fn workspace(home: &Path, root: &Path, extra: &str) -> Workspace {
        std::fs::create_dir_all(root.join(".cyber")).unwrap();
        std::fs::write(
            root.join(".cyber/cyber.toml"),
            format!("notes_dir = \"notes\"\nentry_note = \"notes/A.md\"\n{extra}"),
        )
        .unwrap();
        let mut cfg = Config::defaults_in(home);
        cfg.workspace = Some(root.to_path_buf());
        Workspace::load(&cfg).unwrap()
    }

    #[test]
    fn a_loaded_workspace_keeps_the_stricter_values_until_accepted() {
        let home = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        let shared = "[team]\ninbox = \"shared\"\n\n[guard]\nfail = \"closed\"\n";
        let ws = workspace(home.path(), root, shared);
        assert_eq!(ws.team.inbox, Some(Inbox::Local));
        assert_eq!(ws.guard.fail, Some(Fail::Closed));
        assert_eq!(ws.waiting.len(), 1);
        assert_eq!(ws.waiting[0].setting, "[team] inbox");
        accept_settings(home.path(), &ws).unwrap();
        let ws = workspace(home.path(), root, shared);
        assert_eq!(ws.team.inbox, Some(Inbox::Shared));
        assert!(ws.waiting.is_empty());
        let elsewhere = workspace(other.path(), root, shared);
        assert_eq!(elsewhere.team.inbox, Some(Inbox::Local));
        let ws = workspace(home.path(), root, "[team]\ninbox = \"shared\"\n");
        assert_eq!(ws.guard.fail, Some(Fail::Closed));
        assert_eq!(ws.waiting[0].setting, "[guard] fail");
        workspace(home.path(), root, "min_cyber_version = \"99.0.0\"\n");
        let ws = workspace(home.path(), root, "min_cyber_version = \"0.1.0\"\n");
        assert_eq!(ws.min_cyber_version.as_deref(), Some("99.0.0"));
        assert!(ws.write_refusal().is_some());
        assert!(ws.waiting.iter().any(|w| w.setting == "min_cyber_version"));
    }

    fn snapshot(dir: &Path) -> Vec<(std::path::PathBuf, u64, std::time::SystemTime)> {
        let mut out = Vec::new();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).unwrap().flatten() {
                let meta = std::fs::symlink_metadata(e.path()).unwrap();
                if meta.is_dir() {
                    stack.push(e.path());
                } else {
                    out.push((e.path(), meta.len(), meta.modified().unwrap()));
                }
            }
        }
        out.sort();
        out
    }

    #[test]
    fn a_read_only_load_applies_the_same_values_and_writes_nothing() {
        let home = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        std::fs::create_dir_all(root.join(".cyber")).unwrap();
        std::fs::write(
            root.join(".cyber/cyber.toml"),
            "notes_dir = \"notes\"\nentry_note = \"notes/A.md\"\n[guard]\nfail = \"closed\"\n",
        )
        .unwrap();
        let mut cfg = Config::defaults_in(home.path());
        cfg.workspace = Some(root.to_path_buf());

        let before = snapshot(home.path());
        let ro = Workspace::load_read_only(&cfg).unwrap();
        assert_eq!(snapshot(home.path()), before, "nothing was written");
        assert!(!dir(home.path()).exists(), "no accepted/ folder either");
        assert_eq!(
            ro.guard.fail,
            Some(Fail::Closed),
            "the tighter value is in force"
        );

        let rw = Workspace::load(&cfg).unwrap();
        assert!(dir(home.path()).is_dir());
        assert_eq!(rw.guard.fail, ro.guard.fail);
        assert_eq!(rw.waiting, ro.waiting);
        let recorded = snapshot(home.path());
        let again = Workspace::load_read_only(&cfg).unwrap();
        assert_eq!(snapshot(home.path()), recorded);
        assert_eq!(again.guard.fail, Some(Fail::Closed));
    }

    #[test]
    fn a_read_only_load_still_lists_what_waits() {
        let home = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        let strict = workspace(home.path(), root.path(), "[guard]\nfail = \"closed\"\n");
        assert_eq!(strict.guard.fail, Some(Fail::Closed));
        std::fs::write(
            root.path().join(".cyber/cyber.toml"),
            "notes_dir = \"notes\"\nentry_note = \"notes/A.md\"\n",
        )
        .unwrap();
        let mut cfg = Config::defaults_in(home.path());
        cfg.workspace = Some(root.path().to_path_buf());
        let before = snapshot(home.path());
        let ws = Workspace::load_read_only(&cfg).unwrap();
        assert_eq!(snapshot(home.path()), before);
        assert_eq!(ws.guard.fail, Some(Fail::Closed));
        assert_eq!(ws.waiting[0].setting, "[guard] fail");
    }

    #[test]
    fn a_new_workspace_id_keeps_what_was_accepted() {
        let home = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        let shared = "[team]\ninbox = \"shared\"\n";
        let ws = workspace(home.path(), root.path(), shared);
        assert!(key(Some(&ws)).starts_with("path-"));
        accept_settings(home.path(), &ws).unwrap();
        let id = "01JC7Q5W2N8X3Y4Z5A6B7C8D9E";
        let ws = workspace(
            home.path(),
            root.path(),
            &format!("workspace_id = \"{id}\"\n{shared}"),
        );
        assert_eq!(key(Some(&ws)), id);
        assert_eq!(ws.team.inbox, Some(Inbox::Shared));
        assert!(path(home.path(), id).is_file());
    }

    #[test]
    fn every_agent_marker_is_recognised() {
        for (var, agent) in AGENT_MARKERS {
            let found = agent_marker(|name| (name == var).then(|| "1".to_owned()));
            assert_eq!(found, Some((var, agent)), "{var}");
        }
        for agent in ["Claude Code", "Codex", "OpenCode", "Gemini CLI", "Cursor"] {
            assert!(
                AGENT_MARKERS.iter().any(|(_, a)| *a == agent),
                "no marker for {agent}"
            );
        }
        assert_eq!(agent_marker(|_| None), None);
        assert_eq!(agent_marker(|_| Some(String::new())), None);
    }
}
