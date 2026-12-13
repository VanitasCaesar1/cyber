use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};

use super::files::{codex_hash_of_text, codex_remove, hash_bytes};
use super::map::NodeMap;
use super::plan::ManagedPlan;
use super::rule::{check, Accounts, Kind};
use super::{Env, Paths, Refusal, DIR_MODE, FILE_MODE};

#[derive(Debug, thiserror::Error)]
pub enum InstallError {
    #[error("{0}")]
    Refused(#[from] Refusal),
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
}

fn io_at(path: &Path) -> impl FnOnce(io::Error) -> InstallError + '_ {
    move |source| InstallError::Io {
        path: path.to_path_buf(),
        source,
    }
}

fn temp_beside(path: &Path) -> io::Result<PathBuf> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "not a file path"))?;
    let mut temp = std::ffi::OsString::from(".");
    temp.push(name);
    temp.push(".tmp");
    Ok(path.with_file_name(temp))
}

fn sync_folder(path: &Path) {
    if let Some(parent) = path.parent() {
        if let Ok(dir) = File::open(parent) {
            let _ = dir.sync_all();
        }
    }
}

pub(crate) fn write_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temp = temp_beside(path)?;
    match fs::remove_file(&temp) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let written = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(FILE_MODE)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&temp)?;
        file.set_permissions(fs::Permissions::from_mode(FILE_MODE))?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&temp, path)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&temp);
        return written;
    }
    sync_folder(path);
    Ok(())
}

fn make_folder(path: &Path) -> io::Result<()> {
    match fs::DirBuilder::new().mode(DIR_MODE).create(path) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(()),
        Err(e) => return Err(e),
    }
    fs::set_permissions(path, fs::Permissions::from_mode(DIR_MODE))
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Installed {
    pub written: Vec<PathBuf>,
    pub unchanged: Vec<PathBuf>,
    pub folders: Vec<PathBuf>,
}

fn recheck(plan: &ManagedPlan) -> Result<(), Refusal> {
    for step in &plan.steps {
        check(&plan.paths, plan.env, &step.path, Kind::Target)?;
    }
    check(&plan.paths, plan.env, &plan.paths.node_map, Kind::Target)?;
    Ok(())
}

pub fn install(plan: &ManagedPlan) -> Result<Installed, InstallError> {
    if plan.env.euid != plan.env.trusted_owner {
        return Err(Refusal::NotRoot.into());
    }
    recheck(plan)?;
    let mut done = Installed::default();
    for folder in &plan.folders {
        if !folder.exists() {
            make_folder(folder).map_err(io_at(folder))?;
            done.folders.push(folder.clone());
        }
    }
    for step in &plan.steps {
        if step.current() {
            done.unchanged.push(step.path.clone());
            continue;
        }
        write_file(&step.path, &step.new).map_err(io_at(&step.path))?;
        done.written.push(step.path.clone());
    }
    let text = plan.map.render();
    if plan.map_old.as_deref() == Some(text.as_str())
        && super::plan::mode_is_right(&plan.paths.node_map)
    {
        done.unchanged.push(plan.paths.node_map.clone());
    } else {
        write_file(&plan.paths.node_map, text.as_bytes()).map_err(io_at(&plan.paths.node_map))?;
        done.written.push(plan.paths.node_map.clone());
    }
    Ok(done)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Uninstalled {
    pub removed_users: Vec<String>,
    pub removed: Vec<PathBuf>,
    pub left: Vec<PathBuf>,
    pub map_removed: bool,
    pub remaining_users: usize,
}

fn same_user(map: &NodeMap, accounts: &dyn Accounts, name: &str) -> Result<Vec<u32>, Refusal> {
    let mut uids: Vec<u32> = map
        .users
        .iter()
        .filter(|(_, u)| u.name == name)
        .map(|(uid, _)| *uid)
        .collect();
    if let Some(account) = accounts.lookup(name) {
        if map.users.contains_key(&account.uid) && !uids.contains(&account.uid) {
            uids.push(account.uid);
        }
    } else if uids.is_empty() {
        return Err(Refusal::UnknownUser(name.to_owned()));
    }
    Ok(uids)
}

fn remove_if_matching(
    step_path: &Path,
    recorded: &str,
    out: &mut Uninstalled,
    is_codex: bool,
) -> Result<bool, InstallError> {
    let bytes = match fs::read(step_path) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(true),
        Err(e) => return Err(io_at(step_path)(e)),
    };
    if is_codex {
        let text = String::from_utf8_lossy(&bytes).into_owned();
        if codex_hash_of_text(&text).as_deref() != Some(recorded) {
            out.left.push(step_path.to_path_buf());
            return Ok(false);
        }
        let Some(rest) = codex_remove(&text) else {
            out.left.push(step_path.to_path_buf());
            return Ok(false);
        };
        if rest.is_empty() {
            fs::remove_file(step_path).map_err(io_at(step_path))?;
        } else {
            write_file(step_path, rest.as_bytes()).map_err(io_at(step_path))?;
        }
        out.removed.push(step_path.to_path_buf());
        return Ok(true);
    }
    if hash_bytes(&bytes) != recorded {
        out.left.push(step_path.to_path_buf());
        return Ok(false);
    }
    fs::remove_file(step_path).map_err(io_at(step_path))?;
    out.removed.push(step_path.to_path_buf());
    Ok(true)
}

pub fn uninstall(
    paths: &Paths,
    env: Env,
    accounts: &dyn Accounts,
    users: &[String],
) -> Result<Uninstalled, InstallError> {
    if env.euid != env.trusted_owner {
        return Err(Refusal::NotRoot.into());
    }
    let mut out = Uninstalled::default();
    check(paths, env, &paths.node_map, Kind::Target)?;
    let mut map = match NodeMap::read(&paths.node_map) {
        Ok(Some(map)) => map,
        Ok(None) => return Ok(out),
        Err(_) => return Err(Refusal::ForeignFile(paths.node_map.clone()).into()),
    };
    for name in users {
        for uid in same_user(&map, accounts, name)? {
            if map.users.remove(&uid).is_some() {
                out.removed_users.push(name.clone());
            }
        }
    }
    out.remaining_users = map.users.len();
    if !map.users.is_empty() {
        if !out.removed_users.is_empty() {
            write_file(&paths.node_map, map.render().as_bytes()).map_err(io_at(&paths.node_map))?;
        }
        return Ok(out);
    }
    let recorded: Vec<(String, String)> = map
        .installed
        .iter()
        .map(|(p, h)| (p.clone(), h.clone()))
        .collect();
    for (path, hash) in recorded {
        let path = PathBuf::from(path);
        check(paths, env, &path, Kind::Target)?;
        let is_codex = path == paths.codex_hooks;
        if remove_if_matching(&path, &hash, &mut out, is_codex)? {
            map.installed.remove(path.to_string_lossy().as_ref());
        }
    }
    if !out.left.is_empty() {
        write_file(&paths.node_map, map.render().as_bytes()).map_err(io_at(&paths.node_map))?;
        return Ok(out);
    }
    fs::remove_file(&paths.node_map).map_err(io_at(&paths.node_map))?;
    out.map_removed = true;
    out.removed.push(paths.node_map.clone());
    let mut folders: Vec<PathBuf> = map.created.folders.iter().map(PathBuf::from).collect();
    folders.sort_by_key(|f| std::cmp::Reverse(f.components().count()));
    for folder in folders {
        if fs::remove_dir(&folder).is_ok() {
            out.removed.push(folder);
        }
    }
    Ok(out)
}
