use std::path::{Path, PathBuf};

use serde::Serialize;

use super::managed::{
    self, Accounts, AccountsByUid, Env, InstallError, ManagedAgent, NodeMap, Paths, PlistReader,
    PolicyUser, PolicyWhy, Refusal, UserArg,
};
use super::Node;
use crate::hooks::{self, GuardAgent, ManagedRow};

pub const HIDDEN_BY_MDM: &str = "Claude Code reads an MDM policy on this Mac instead of Cyber's drop-in. Ask its administrator to set managedSourcesBehavior to \"merge\", or to add Cyber's hooks to it.";

pub const REFUSED: u8 = 2;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Out {
    pub stdout: String,
    pub stderr: String,
    pub code: u8,
}

impl Out {
    fn line(&mut self, text: impl AsRef<str>) {
        self.stdout.push_str(text.as_ref());
        self.stdout.push('\n');
    }

    fn refused(refusal: &Refusal) -> Out {
        Out {
            stdout: String::new(),
            stderr: format!("{refusal}\n"),
            code: REFUSED,
        }
    }

    fn failed(error: &InstallError) -> Out {
        match error {
            InstallError::Refused(refusal) => Out::refused(refusal),
            InstallError::Io { .. } => Out {
                stdout: String::new(),
                stderr: format!("{error}\n"),
                code: 1,
            },
        }
    }
}

pub struct InstallRequest<'a> {
    pub users: &'a [UserArg],
    pub agents: &'a [ManagedAgent],
    pub guard_timeout_ms: u64,
    pub check: bool,
}

fn agents_or_all(agents: &[ManagedAgent]) -> Vec<ManagedAgent> {
    if agents.is_empty() {
        ManagedAgent::ALL.to_vec()
    } else {
        agents.to_vec()
    }
}

fn hidden_by_mdm(
    paths: &Paths,
    accounts: &dyn Accounts,
    plist: &dyn PlistReader,
    map: &NodeMap,
) -> bool {
    if map.recorded(&paths.drop_in).is_none() {
        return false;
    }
    let users: Vec<PolicyUser> = map
        .users
        .values()
        .filter_map(|u| {
            Some(PolicyUser {
                name: u.name.clone(),
                home: accounts.lookup(&u.name)?.home,
            })
        })
        .collect();
    managed::policy(paths, &users, plist)
        .iter()
        .any(|row| row.agent == ManagedAgent::ClaudeCode && row.why == PolicyWhy::HiddenByMdm)
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn note_policy(
    out: &mut Out,
    paths: &Paths,
    accounts: &dyn Accounts,
    plist: &dyn PlistReader,
    map: &NodeMap,
) {
    if hidden_by_mdm(paths, accounts, plist, map) {
        out.line(HIDDEN_BY_MDM);
    }
}

fn written(out: &mut Out, done: &managed::Installed) {
    for path in &done.written {
        out.line(format!("Wrote {}", path.display()));
    }
    if done.written.is_empty() {
        out.line(format!(
            "Nothing to write: {} already in place.",
            plural(done.unchanged.len(), "file is", "files are")
        ));
    }
}

pub fn install(
    paths: &Paths,
    env: Env,
    accounts: &dyn Accounts,
    plist: &dyn PlistReader,
    bin: &Path,
    request: &InstallRequest<'_>,
) -> Out {
    let agents = agents_or_all(request.agents);
    let plan = match managed::plan(
        paths,
        env,
        accounts,
        request.users,
        &agents,
        bin,
        request.guard_timeout_ms,
    ) {
        Ok(plan) => plan,
        Err(refusal) => return Out::refused(&refusal),
    };
    let mut out = Out::default();
    if request.check {
        let changes = plan.diff();
        for change in &changes {
            out.stdout.push_str(&change.render());
        }
        out.code = u8::from(!changes.is_empty());
        return out;
    }
    match managed::install(&plan) {
        Ok(done) => written(&mut out, &done),
        Err(error) => return Out::failed(&error),
    }
    note_policy(&mut out, paths, accounts, plist, plan.map());
    out
}

pub fn uninstall(
    paths: &Paths,
    env: Env,
    accounts: &dyn Accounts,
    plist: &dyn PlistReader,
    users: &[String],
) -> Out {
    let done = match managed::uninstall(paths, env, accounts, users) {
        Ok(done) => done,
        Err(error) => return Out::failed(&error),
    };
    let mut out = Out::default();
    for name in &done.removed_users {
        out.line(format!("Removed {name} from the node map."));
    }
    if done.remaining_users > 0 {
        out.line(format!(
            "{} still mapped, so the managed files stay.",
            plural(done.remaining_users, "user is", "users are")
        ));
    } else {
        for path in &done.removed {
            out.line(format!("Removed {}", path.display()));
        }
        for path in &done.left {
            out.line(format!(
                "Left {}: it no longer matches what Cyber wrote.",
                path.display()
            ));
        }
        if !done.left.is_empty() {
            out.line(
                "The node map stays with no users, so the hooks that remain still know they are Cyber's.",
            );
        }
        if done.removed.is_empty() && done.left.is_empty() && done.removed_users.is_empty() {
            out.line("Nothing to remove: there is no node map.");
        }
    }
    if let Ok(Some(map)) = NodeMap::read(&paths.node_map) {
        note_policy(&mut out, paths, accounts, plist, &map);
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Disagreement {
    pub user: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HooksStatus {
    pub mapped: bool,
    pub error: Option<String>,
    pub users: Vec<String>,
    pub agents: Vec<ManagedRow>,
    pub rerun: bool,
    pub disagreements: Vec<Disagreement>,
    pub sudo_without_password: Vec<String>,
    pub unmapped_users: Vec<String>,
    pub ok: bool,
}

impl HooksStatus {
    fn empty() -> HooksStatus {
        HooksStatus {
            mapped: false,
            error: None,
            users: Vec::new(),
            agents: Vec::new(),
            rerun: false,
            disagreements: Vec::new(),
            sudo_without_password: Vec::new(),
            unmapped_users: Vec::new(),
            ok: false,
        }
    }

    pub fn hidden_by_mdm(&self) -> bool {
        self.agents
            .iter()
            .any(|r| r.agent == ManagedAgent::ClaudeCode.name() && r.why == "hidden_by_mdm")
    }
}

pub struct Deep<'a> {
    pub sudo: &'a dyn Fn(&str) -> Option<bool>,
    pub home_roots: &'a [PathBuf],
    pub root: bool,
}

pub struct StatusInputs<'a> {
    pub paths: &'a Paths,
    pub accounts: &'a dyn Accounts,
    pub by_uid: &'a dyn AccountsByUid,
    pub plist: &'a dyn PlistReader,
    pub bin: &'a Path,
    pub user: Option<&'a str>,
    pub deep: Option<Deep<'a>>,
}

fn selected(paths: &Paths, map: &NodeMap) -> Vec<ManagedAgent> {
    let chosen: Vec<ManagedAgent> = ManagedAgent::ALL
        .into_iter()
        .filter(|agent| {
            let file = match agent {
                ManagedAgent::ClaudeCode => &paths.drop_in,
                ManagedAgent::Codex => &paths.codex_hooks,
            };
            map.recorded(file).is_some()
        })
        .collect();
    if chosen.is_empty() {
        ManagedAgent::ALL.to_vec()
    } else {
        chosen
    }
}

fn disagreements(map: &NodeMap, only: Option<&str>) -> Vec<Disagreement> {
    let mut out = Vec::new();
    for user in map.users.values() {
        if only.is_some_and(|name| name != user.name) || !user.unattended {
            continue;
        }
        let home = Path::new(&user.home);
        if let Ok(Some(node)) = Node::read(home) {
            if node.attended {
                out.push(Disagreement {
                    user: user.name.clone(),
                    detail: format!(
                        "the node map pins {} as unattended, and {} says attended; the pin wins for the managed hooks, and a person has to run the root step again or change node.toml to settle it",
                        user.name,
                        super::paths(home).node.display()
                    ),
                });
            }
        }
    }
    out
}

fn has_agent_folder(home: &Path) -> bool {
    home.join(".claude").is_dir() || home.join(".codex").is_dir()
}

fn unmapped(map: &NodeMap, accounts: &dyn Accounts, roots: &[PathBuf]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for root in roots {
        for entry in std::fs::read_dir(root).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(account) = accounts.lookup(&name) else {
                continue;
            };
            if map.users.contains_key(&account.uid) || !has_agent_folder(&account.home) {
                continue;
            }
            if !out.contains(&name) {
                out.push(name);
            }
        }
    }
    out.sort();
    out
}

fn installed_program(paths: &Paths) -> Option<PathBuf> {
    [GuardAgent::ClaudeCode, GuardAgent::Codex]
        .into_iter()
        .find_map(|agent| {
            let entry = hooks::managed_guard_entry(paths, agent).ok()??;
            hooks::command_program(&entry.command).map(PathBuf::from)
        })
}

pub fn read_status(inputs: &StatusInputs<'_>) -> Result<HooksStatus, Refusal> {
    let paths = inputs.paths;
    let map = match NodeMap::read(&paths.node_map) {
        Ok(Some(map)) => map,
        Ok(None) => return Ok(HooksStatus::empty()),
        Err(e) => {
            return Ok(HooksStatus {
                error: Some(format!("{} cannot be read: {e}", paths.node_map.display())),
                ..HooksStatus::empty()
            })
        }
    };
    if let Some(name) = inputs.user {
        if !map.users.values().any(|u| u.name == name) {
            return Err(Refusal::UnknownUser(name.to_owned()));
        }
    }
    let agents = selected(paths, &map);
    let rows: Vec<ManagedRow> =
        hooks::managed_rows_for(paths, inputs.by_uid, inputs.plist, inputs.user)
            .into_iter()
            .filter(|row| agents.iter().any(|a| a.name() == row.agent))
            .collect();
    let named = installed_program(paths);
    let bin = named.as_deref().unwrap_or(inputs.bin);
    let rerun = managed::expected_hashes(paths, &agents, bin, map.guard_timeout_ms)
        .iter()
        .any(|(path, hash)| map.recorded(path).is_some_and(|recorded| recorded != hash));
    let names: Vec<String> = map
        .users
        .values()
        .filter(|u| inputs.user.is_none_or(|name| name == u.name))
        .map(|u| u.name.clone())
        .collect();
    let (sudo_without_password, unmapped_users) = match &inputs.deep {
        None => (Vec::new(), Vec::new()),
        Some(deep) => (
            names
                .iter()
                .filter(|name| (deep.sudo)(name) == Some(true))
                .cloned()
                .collect(),
            if deep.root && inputs.user.is_none() {
                unmapped(&map, inputs.accounts, deep.home_roots)
            } else {
                Vec::new()
            },
        ),
    };
    let ok = rows.iter().all(|r| r.installed && r.allowed);
    Ok(HooksStatus {
        mapped: true,
        error: None,
        users: names,
        agents: rows,
        rerun,
        disagreements: disagreements(&map, inputs.user),
        sudo_without_password,
        unmapped_users,
        ok,
    })
}

fn agent_text(row: &ManagedRow) -> String {
    let mut text = format!(
        "{:<12} installed {}, allowed {}, why {}",
        row.agent,
        if row.installed { "yes" } else { "no" },
        if row.allowed { "yes" } else { "no" },
        row.why
    );
    if row.unpinned {
        text.push_str(", unpinned (an administrator's requirements.toml has no pin)");
    }
    if row.user_off {
        text.push_str(", user_off (the user's own Codex config turns hooks off)");
    }
    text
}

fn rerun_text(users: &[String]) -> String {
    let flags: String = users.iter().map(|u| format!(" --user {u}")).collect();
    format!(
        "The root step must run again: the recorded hashes differ from what this binary would write. Run sudo cyber fleet hooks install{flags} with the same --home and --agent options as before."
    )
}

pub fn render_status(status: &HooksStatus, paths: &Paths) -> Out {
    let mut out = Out {
        code: u8::from(!status.ok),
        ..Out::default()
    };
    if let Some(why) = &status.error {
        out.line(why);
        return out;
    }
    if !status.mapped {
        out.line(format!(
            "No managed hooks: there is no node map at {}. Install them with: sudo cyber fleet hooks install --user <name>",
            paths.node_map.display()
        ));
        return out;
    }
    out.line(format!(
        "Node map {}: {}",
        paths.node_map.display(),
        if status.users.is_empty() {
            "no mapped users".to_owned()
        } else {
            status.users.join(", ")
        }
    ));
    for row in &status.agents {
        out.line(agent_text(row));
    }
    if status.hidden_by_mdm() {
        out.line(HIDDEN_BY_MDM);
    }
    for d in &status.disagreements {
        out.line(format!("Disagreement: {}", d.detail));
    }
    if status.rerun {
        out.line(rerun_text(&status.users));
    }
    for name in &status.sudo_without_password {
        out.line(format!(
            "Warning: {name} can run sudo without a password, so an agent running as {name} can change the managed files."
        ));
    }
    if !status.unmapped_users.is_empty() {
        out.line(format!(
            "Users with an agent config folder who are not mapped: {}. Their agents run without the managed hooks; add them with: sudo cyber fleet hooks install{}",
            status.unmapped_users.join(", "),
            status
                .unmapped_users
                .iter()
                .map(|u| format!(" --user {u}"))
                .collect::<String>()
        ));
    }
    out
}

pub fn summary(status: &HooksStatus) -> Vec<String> {
    if !status.mapped {
        return Vec::new();
    }
    let parts: Vec<String> = status
        .agents
        .iter()
        .map(|r| {
            format!(
                "{} {}{}",
                r.agent,
                match (r.installed, r.allowed) {
                    (false, _) => "not installed".to_owned(),
                    (true, true) => "installed, allowed".to_owned(),
                    (true, false) => format!("installed, not allowed ({})", r.why),
                },
                if r.user_off {
                    ", the user's config turns hooks off"
                } else {
                    ""
                }
            )
        })
        .collect();
    let mut lines = vec![format!(
        "Managed hooks: {} (cyber fleet hooks status)",
        parts.join("; ")
    )];
    if status.rerun {
        lines.push("  The root step must run again: sudo cyber fleet hooks install".to_owned());
    }
    for d in &status.disagreements {
        lines.push(format!(
            "  {}: node.toml says attended, the node map pins unattended",
            d.user
        ));
    }
    lines
}
