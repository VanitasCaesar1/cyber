pub mod fetch;
pub mod record;
pub mod swap;
pub mod tools;
pub mod trust;

use std::cmp::Ordering;
use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use crate::error::{Error, Result};
use crate::onboard::install::HOMEBREW_BINS;

pub use fetch::Source;
pub use record::Record;
pub use swap::Phase;
#[cfg(target_os = "macos")]
pub use tools::SystemTools;
pub use tools::{Download, Reason, SelfCheck, Tools};

use fetch::Chip;
use swap::{Journal, JOURNAL_FORMAT};
use trust::{APP_NAME, KEY_CONTRACT, KEY_VERSION};

#[cfg(test)]
mod tests;

#[derive(Debug, Clone)]
pub struct Paths {
    pub apps: PathBuf,
    pub home: PathBuf,
    pub brew_prefixes: Vec<PathBuf>,
    pub path_dirs: Vec<PathBuf>,
}

impl Paths {
    pub fn system(home: &Path) -> Paths {
        let mut brew_prefixes: Vec<PathBuf> = std::env::var_os("HOMEBREW_PREFIX")
            .filter(|prefix| !prefix.is_empty())
            .map(PathBuf::from)
            .into_iter()
            .collect();
        for bin in HOMEBREW_BINS {
            if let Some(prefix) = Path::new(bin).parent() {
                if !brew_prefixes.iter().any(|p| p == prefix) {
                    brew_prefixes.push(prefix.to_path_buf());
                }
            }
        }
        Paths {
            apps: PathBuf::from("/Applications"),
            home: home.to_path_buf(),
            brew_prefixes,
            path_dirs: std::env::var_os("PATH")
                .map(|path| std::env::split_paths(&path).collect())
                .unwrap_or_default(),
        }
    }

    pub fn app(&self) -> PathBuf {
        self.apps.join(APP_NAME)
    }

    pub fn staging(&self) -> PathBuf {
        self.apps.join(".cyber-staging")
    }

    pub fn new_dir(&self) -> PathBuf {
        self.staging().join("new")
    }

    pub fn new_app(&self) -> PathBuf {
        self.new_dir().join(APP_NAME)
    }

    pub fn download_dir(&self) -> PathBuf {
        self.staging().join("download")
    }

    pub fn removing_dir(&self) -> PathBuf {
        self.staging().join("removing")
    }

    pub fn lock_path(&self) -> PathBuf {
        self.staging().join("lock")
    }

    pub fn journal_path(&self) -> PathBuf {
        self.staging().join("journal.json")
    }

    pub fn previous_dir(&self) -> PathBuf {
        record::app_dir(&self.home).join("previous")
    }

    pub fn previous_app(&self) -> PathBuf {
        self.previous_dir().join(APP_NAME)
    }

    pub fn partial_dir(&self) -> PathBuf {
        record::app_dir(&self.home).join("previous.partial")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
    Yes,
    No,
    NoTerminal,
}

#[derive(Debug, Clone, Copy)]
pub struct Timing {
    pub self_check: Duration,
    pub quit_wait: Duration,
    pub poll: Duration,
}

impl Default for Timing {
    fn default() -> Timing {
        Timing {
            self_check: Duration::from_secs(20),
            quit_wait: Duration::from_secs(10),
            poll: Duration::from_millis(250),
        }
    }
}

pub struct Env<'a> {
    pub paths: &'a Paths,
    pub tools: &'a dyn Tools,
    pub answer: &'a dyn Fn(&str) -> Reply,
    pub source: Source,
    pub timing: Timing,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Done {
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Owner {
    Homebrew,
    ThisHome(Record),
    OtherHome(String),
    Nobody(Option<String>),
    Missing,
}

fn refused(message: impl Into<String>) -> Error {
    Error::Refused(message.into())
}

fn shown(version: &Option<String>) -> String {
    version
        .clone()
        .unwrap_or_else(|| "of unknown version".to_owned())
}

fn installed_version(paths: &Paths, tools: &dyn Tools) -> Option<String> {
    tools.plist_read(&trust::info_plist(&paths.app()), KEY_VERSION)
}

fn homebrew_owns(paths: &Paths) -> bool {
    paths
        .brew_prefixes
        .iter()
        .any(|prefix| prefix.join("Caskroom").join("cyber").exists())
}

pub fn owner(paths: &Paths, tools: &dyn Tools) -> Owner {
    if homebrew_owns(paths) {
        return Owner::Homebrew;
    }
    let app = paths.app();
    if !swap::exists(&app) {
        return Owner::Missing;
    }
    let found = installed_version(paths, tools);
    if let Some(record) = record::read(&paths.home) {
        if record.path == app
            && record::binary_sha256(&app).as_deref() == Some(&record.binary_sha256)
        {
            return Owner::ThisHome(record);
        }
    }
    if tools.codesign_verify(&app, trust::REQUIREMENT).is_ok() {
        Owner::OtherHome(shown(&found))
    } else {
        Owner::Nobody(found)
    }
}

pub fn recover(env: &Env) -> Result<Done> {
    locked(env, |_| Ok(()))
}

fn brew_line() -> Error {
    refused("Homebrew installed Cyber.app. Use brew upgrade --cask cyber (or brew uninstall --cask cyber).")
}

fn not_installed_line() -> Error {
    refused("Cyber.app is not installed. Run cyber app install.")
}

fn nobody_line() -> Error {
    refused("Cyber.app in /Applications wasn't installed by cyber app install. Run cyber app install to replace it.")
}

fn no_previous_line() -> Error {
    refused("There is no previous Cyber to go back to.")
}

fn locked(env: &Env, run: impl FnOnce(&mut Done) -> Result<()>) -> Result<Done> {
    swap::check_writable(env.paths)?;
    let mut done = Done::default();
    let result = {
        let _lock = swap::lock(env.paths, env.tools)?;
        let recovered = swap::recover(env.paths, env.tools);
        match recovered {
            Ok(lines) => {
                done.lines.extend(lines);
                run(&mut done)
            }
            Err(e) => Err(e),
        }
    };
    swap::tidy(env.paths);
    result.map(|()| done)
}

fn confirm(env: &Env, question: &str, said_no: &str, no_terminal: &str) -> Result<()> {
    match (env.answer)(question) {
        Reply::Yes => Ok(()),
        Reply::No => Err(refused(said_no)),
        Reply::NoTerminal => Err(refused(no_terminal)),
    }
}

fn ensure_closed(env: &Env) -> Result<()> {
    let app = env.paths.app();
    if !env.tools.running(&app) {
        return Ok(());
    }
    confirm(
        env,
        "Cyber is open. Quit it now? [y/N]",
        "Quit Cyber, then run this again.",
        "Cyber is open; quit it, then run this again.",
    )?;
    let open = || refused("Cyber is still open. Quit it, then run this again.");
    env.tools.quit_app(&app).map_err(|_| open())?;
    let deadline = Instant::now() + env.timing.quit_wait;
    while env.tools.running(&app) {
        if Instant::now() >= deadline {
            return Err(open());
        }
        thread::sleep(env.timing.poll);
    }
    Ok(())
}

#[derive(Debug, Clone)]
struct Old {
    version: Option<String>,
    ours: bool,
    hash: Option<String>,
}

struct Prepared {
    asset: Option<String>,
    asset_sha256: Option<String>,
    new_hash: String,
    contract: Option<u32>,
}

fn path_engine_contract(env: &Env) -> Option<(Option<String>, Option<u32>)> {
    let paths = env.paths;
    let app = paths.app();
    let engine = paths
        .path_dirs
        .iter()
        .map(|dir| dir.join("cyber"))
        .find(|path| {
            fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
                && !path.starts_with(&app)
        })?;
    let version = env.tools.run_engine_version(&engine).ok();
    let contract = scratch(|dir| env.tools.run_engine_status(&engine, dir).ok())
        .flatten()
        .and_then(|text| trust::contract_of(&text));
    Some((version, contract))
}

fn scratch<T>(run: impl FnOnce(&Path) -> T) -> Option<T> {
    let dir = tempfile::tempdir().ok()?;
    for part in ["home", "user"] {
        fs::create_dir(dir.path().join(part)).ok()?;
    }
    Some(run(dir.path()))
}

fn engine_tell(env: &Env, bundled: u32) -> Option<String> {
    let (_, contract) = path_engine_contract(env)?;
    let got = contract.unwrap_or(0);
    (got < bundled).then(|| {
        format!(
            "The cyber on PATH is older than the app's engine (contract {got}, the app's is {bundled}); update it from the app's Install step."
        )
    })
}

fn clean_on_error<T>(env: &Env, result: Result<T>) -> Result<T> {
    if result.is_err() {
        swap::clean_work(env.paths);
    }
    result
}

fn prepare(env: &Env, version: &str, has_old: bool) -> Result<Prepared> {
    let (paths, tools) = (env.paths, env.tools);
    let chip = Chip::of(tools.is_arm64());
    let asset = fetch::asset_name(version, chip);
    let sum_name = fetch::checksum_name(&asset);
    let download = paths.download_dir();
    fs::create_dir_all(&download).map_err(|e| Error::io_at(&download, e))?;
    let (zip, sum) = (download.join(&asset), download.join(&sum_name));
    for (file, dest) in [(&asset, &zip), (&sum_name, &sum)] {
        let url = env.source.file_url(version, file);
        match tools.curl_get(&url, dest, env.source.protocols()) {
            Ok(()) => {}
            Err(Download::Missing) => {
                return Err(refused(format!(
                    "Cyber {version} is not notarised yet. Nothing was installed."
                )))
            }
            Err(Download::Failed(why)) => {
                return Err(refused(format!(
                    "Couldn't download {file} ({why}). Nothing was installed; run the command again to retry."
                )))
            }
        }
    }
    let listed = fs::read_to_string(&sum)
        .ok()
        .and_then(|text| fetch::parse_checksum(&text, &asset));
    let asset_sha256 = record::file_sha256(&zip)?;
    if listed.as_deref() != Some(asset_sha256.as_str()) {
        return Err(refused(format!(
            "{asset} doesn't match its .sha256. Nothing was installed."
        )));
    }
    let shape = || {
        refused(format!(
            "{asset} doesn't hold exactly one Cyber.app. Nothing was installed."
        ))
    };
    let unpacked = paths.new_dir();
    fs::create_dir_all(&unpacked).map_err(|e| Error::io_at(&unpacked, e))?;
    tools.ditto_unpack(&zip, &unpacked).map_err(|_| shape())?;
    let app = trust::single_app(&unpacked).ok_or_else(shape)?;
    let checked = trust::check(tools, &app, Some(version), env.timing.self_check)?;
    let new_hash = record::binary_sha256(&app).ok_or_else(shape)?;
    if has_old {
        ensure_closed(env)?;
    }
    Ok(Prepared {
        asset: Some(asset),
        asset_sha256: Some(asset_sha256),
        new_hash,
        contract: Some(checked.contract),
    })
}

struct Commit {
    version: String,
    prepared: Prepared,
    old: Option<Old>,
    keep_old: bool,
    new_ours: bool,
}

fn commit(env: &Env, change: Commit) -> Result<()> {
    let (paths, tools) = (env.paths, env.tools);
    let old = change.old.clone();
    let mut journal = Journal {
        format: JOURNAL_FORMAT,
        phase: Phase::Staged,
        version: change.version.clone(),
        staged: paths.new_app(),
        archive: change.keep_old.then(|| paths.previous_app()),
        new_binary_sha256: change.prepared.new_hash.clone(),
        old_binary_sha256: old.as_ref().and_then(|o| o.hash.clone()),
        old_ours: old.as_ref().is_some_and(|o| o.ours),
        old_version: old.as_ref().and_then(|o| o.version.clone()),
        home: paths.home.clone(),
        new_ours: change.new_ours,
        asset: change.prepared.asset.clone(),
        asset_sha256: change.prepared.asset_sha256.clone(),
    };
    swap::write_journal(paths, &journal)?;
    let placed = if old.is_some() {
        tools.swap(&journal.staged, &paths.app())
    } else {
        tools.rename(&journal.staged, &paths.app())
    };
    if let Err(e) = placed {
        swap::clear_journal(paths)?;
        swap::clean_work(paths);
        return Err(refused(format!(
            "Couldn't put Cyber {} in place ({e}). Nothing was changed.",
            change.version
        )));
    }
    swap::finish(paths, tools, &mut journal)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Command {
    Install { replace: bool },
    Update,
}

#[derive(Debug, Clone, Default)]
pub struct InstallOptions {
    pub version: Option<String>,
    pub replace: bool,
}

pub fn install(env: &Env, options: &InstallOptions) -> Result<Done> {
    change(
        env,
        options.version.as_deref(),
        Command::Install {
            replace: options.replace,
        },
    )
}

pub fn update(env: &Env, version: Option<&str>) -> Result<Done> {
    change(env, version, Command::Update)
}

fn change(env: &Env, requested: Option<&str>, command: Command) -> Result<Done> {
    if let Some(version) = requested {
        fetch::check_version(version)?;
    }
    env.source.require_version(requested)?;
    locked(env, |done| {
        let (paths, tools) = (env.paths, env.tools);
        let owner = owner(paths, tools);
        let installed = match &owner {
            Owner::ThisHome(record) => {
                installed_version(paths, tools).or_else(|| Some(record.version.clone()))
            }
            _ => installed_version(paths, tools),
        };
        match (&owner, command) {
            (Owner::Homebrew, _) => return Err(brew_line()),
            (Owner::Missing, Command::Update) => return Err(not_installed_line()),
            (Owner::Nobody(_), Command::Update) => return Err(nobody_line()),
            _ => {}
        }
        let version = match requested {
            Some(version) => version.to_owned(),
            None => env.source.latest(tools)?,
        };
        let update_like = matches!(owner, Owner::ThisHome(_))
            || (command == Command::Update && matches!(owner, Owner::OtherHome(_)));
        if let (true, Some(have)) = (update_like, &installed) {
            match fetch::compare(&version, have) {
                Some(Ordering::Equal) => {
                    done.lines
                        .push(format!("Cyber {version} is already installed."));
                    return Ok(());
                }
                Some(Ordering::Less) if requested.is_none() => {
                    return Err(refused(format!(
                        "The latest release ({version}) is older than the installed Cyber ({have}). Nothing changed."
                    )))
                }
                Some(Ordering::Less) => confirm(
                    env,
                    &format!("Install the older Cyber {version} over {have}? [y/N]"),
                    "Nothing changed.",
                    &format!("Going back to {version} needs a yes; run this in a terminal."),
                )?,
                _ => {}
            }
        }
        let replace = matches!(command, Command::Install { replace: true });
        let replace_line = "Cyber.app in /Applications wasn't installed by cyber app install; run with --replace to replace it.";
        match &owner {
            Owner::Nobody(found) if !replace => confirm(
                env,
                &format!(
                    "Cyber {} is in /Applications, and cyber app install didn't put it there. Replace it with {version}? The old one is kept for cyber app rollback. [y/N]",
                    shown(found)
                ),
                "Nothing changed.",
                replace_line,
            )?,
            Owner::OtherHome(found) if !replace => confirm(
                env,
                &format!(
                    "Cyber {found} in /Applications was installed from another account or home. Replace it with {version}? The old one is kept for cyber app rollback. [y/N]"
                ),
                "Nothing changed.",
                if command == Command::Update {
                    "Cyber.app in /Applications wasn't installed by cyber app install; run cyber app install --replace to replace it."
                } else {
                    replace_line
                },
            )?,
            _ => {}
        }
        let old = match &owner {
            Owner::Missing => None,
            other => Some(Old {
                version: installed,
                ours: !matches!(other, Owner::Nobody(_)),
                hash: record::binary_sha256(&paths.app()),
            }),
        };
        let prepared = clean_on_error(env, prepare(env, &version, old.is_some()))?;
        let contract = prepared.contract;
        commit(
            env,
            Commit {
                version: version.clone(),
                prepared,
                old,
                keep_old: true,
                new_ours: true,
            },
        )?;
        done.lines.push(format!("Cyber {version} installed."));
        if let Some(line) = contract.and_then(|c| engine_tell(env, c)) {
            done.lines.push(line);
        }
        Ok(())
    })
}

pub fn rollback(env: &Env) -> Result<Done> {
    locked(env, |done| {
        let (paths, tools) = (env.paths, env.tools);
        let record = match owner(paths, tools) {
            Owner::Homebrew => return Err(brew_line()),
            Owner::Missing => return Err(not_installed_line()),
            Owner::Nobody(_) => return Err(nobody_line()),
            Owner::OtherHome(_) => return Err(no_previous_line()),
            Owner::ThisHome(record) => record,
        };
        let previous = record
            .previous
            .clone()
            .filter(|_| swap::exists(&paths.previous_app()))
            .ok_or_else(no_previous_line)?;
        let back = shown(&previous.version);
        if previous.ours {
            trust::check(
                tools,
                &paths.previous_app(),
                previous.version.as_deref(),
                env.timing.self_check,
            )?;
        } else {
            confirm(
                env,
                &format!(
                    "Put back Cyber {back}, which was on this Mac before cyber app install replaced it? It is not a release cyber app can check. [y/N]"
                ),
                "Nothing changed.",
                &format!("Going back to {back} needs a yes; run this in a terminal."),
            )?;
        }
        ensure_closed(env)?;
        let newer = installed_version(paths, tools).or_else(|| Some(record.version.clone()));
        let staged = (|| -> Result<String> {
            let dir = paths.new_dir();
            fs::create_dir_all(&dir).map_err(|e| Error::io_at(&dir, e))?;
            tools
                .copy_tree(&paths.previous_app(), &paths.new_app())
                .map_err(|why| {
                    refused(format!(
                        "Couldn't copy the previous Cyber ({why}). Nothing was changed."
                    ))
                })?;
            record::binary_sha256(&paths.new_app()).ok_or_else(|| {
                refused(
                    "The previous Cyber is damaged (it has no app binary). Nothing was changed.",
                )
            })
        })();
        let new_hash = clean_on_error(env, staged)?;
        let version = previous
            .version
            .clone()
            .or_else(|| tools.plist_read(&trust::info_plist(&paths.previous_app()), KEY_VERSION))
            .unwrap_or_else(|| "unknown".to_owned());
        commit(
            env,
            Commit {
                version,
                prepared: Prepared {
                    asset: None,
                    asset_sha256: None,
                    new_hash,
                    contract: None,
                },
                old: Some(Old {
                    version: newer.clone(),
                    ours: true,
                    hash: record::binary_sha256(&paths.app()),
                }),
                keep_old: false,
                new_ours: previous.ours,
            },
        )?;
        done.lines.push(format!(
            "Cyber {back} is back; {} was removed.",
            shown(&newer)
        ));
        Ok(())
    })
}

fn forget_files(paths: &Paths) -> Result<()> {
    record::remove(&paths.home)?;
    swap::remove_previous(paths)
}

pub fn uninstall(env: &Env, forget: bool) -> Result<Done> {
    if forget {
        return forget_only(env);
    }
    locked(env, |done| {
        let paths = env.paths;
        match owner(paths, env.tools) {
            Owner::Homebrew => Err(brew_line()),
            Owner::Missing => {
                forget_files(paths)?;
                done.lines.push("Cyber.app is not installed.".to_owned());
                Ok(())
            }
            Owner::Nobody(_) | Owner::OtherHome(_) => Err(refused(
                "cyber app uninstall removes only an app this home installed. Cyber.app in /Applications was not; move it to the Trash yourself.",
            )),
            Owner::ThisHome(_) => {
                ensure_closed(env)?;
                let removing = paths.removing_dir();
                fs::create_dir_all(&removing).map_err(|e| Error::io_at(&removing, e))?;
                let target = removing.join(APP_NAME);
                env.tools
                    .rename(&paths.app(), &target)
                    .map_err(|e| Error::io_at(&paths.app(), e))?;
                swap::clean_work(paths);
                forget_files(paths)?;
                done.lines.push(
                    "Cyber.app, its previous copy and its record were removed. The cyber command on PATH stays."
                        .to_owned(),
                );
                Ok(())
            }
        }
    })
}

fn forget_only(env: &Env) -> Result<Done> {
    let paths = env.paths;
    let work = |done: &mut Done| -> Result<()> {
        let stays = if homebrew_owns(paths) {
            "Homebrew's Cyber.app"
        } else {
            "Cyber.app"
        };
        forget_files(paths)?;
        done.lines.push(format!(
            "The record and previous copy were removed; {stays} stays."
        ));
        Ok(())
    };
    if swap::check_writable(paths).is_ok() {
        return locked(env, work);
    }
    let mut done = Done::default();
    work(&mut done)?;
    Ok(done)
}

pub fn status(env: &Env) -> Result<Vec<String>> {
    let (paths, tools) = (env.paths, env.tools);
    let owner = owner(paths, tools);
    let app = paths.app();
    let version = installed_version(paths, tools);
    let app_contract = tools
        .plist_read(&trust::info_plist(&app), KEY_CONTRACT)
        .and_then(|text| text.parse::<u32>().ok());
    let mut lines = Vec::new();
    if matches!(owner, Owner::Missing) {
        lines.push("app: not installed".to_owned());
    } else {
        lines.push(format!(
            "app: Cyber {} at {}",
            shown(&version),
            app.display()
        ));
    }
    lines.push(format!(
        "owner: {}",
        match &owner {
            Owner::Homebrew => "Homebrew (brew upgrade --cask cyber)",
            Owner::ThisHome(_) => "this home (cyber app install)",
            Owner::OtherHome(_) => "another account or home",
            Owner::Nobody(_) => "nobody (cyber app install did not put it there)",
            Owner::Missing => "none",
        }
    ));
    lines.push(match &owner {
        Owner::Missing => "signature: not checked".to_owned(),
        _ => match tools.codesign_verify(&app, trust::REQUIREMENT) {
            Ok(()) => format!("signature: ok (Developer ID, team {})", trust::TEAM),
            Err(why) => format!("signature: failed ({why})"),
        },
    });
    let previous = record::read(&paths.home)
        .and_then(|r| r.previous)
        .filter(|_| swap::exists(&paths.previous_app()));
    lines.push(match previous {
        Some(p) if p.ours => format!(
            "previous: Cyber {} (cyber app rollback puts it back)",
            shown(&p.version)
        ),
        Some(p) => format!(
            "previous: Cyber {} (cyber app rollback puts it back after a yes; it is not a release cyber app can check)",
            shown(&p.version)
        ),
        None => "previous: none".to_owned(),
    });
    lines.push(match swap::read_journal(paths) {
        Ok(None) => "journal: none".to_owned(),
        Ok(Some(j)) => match swap::from_another_home(paths, &j) {
            Some(_) => format!(
                "journal: unfinished, from another account or home ({})",
                j.home.display()
            ),
            None => format!(
                "journal: unfinished ({}); the next cyber app command finishes it",
                j.phase.name()
            ),
        },
        Err(e) => format!("journal: unreadable ({e})"),
    });
    let app_says = match (&version, app_contract) {
        (Some(v), Some(c)) => format!("the app's engine: {v}, contract {c}"),
        (Some(v), None) => format!("the app's engine: {v}"),
        _ => "no app".to_owned(),
    };
    lines.push(match path_engine_contract(env) {
        None => format!("engine on PATH: none found ({app_says})"),
        Some((found, contract)) => {
            let older = matches!((contract.unwrap_or(0), app_contract), (got, Some(c)) if got < c);
            let named = match (found, contract) {
                (Some(v), Some(c)) => format!("{v}, contract {c}"),
                (Some(v), None) => format!("{v}, no contract"),
                (None, _) => "unknown version".to_owned(),
            };
            if older {
                format!(
                    "engine on PATH: {named} ({app_says}; update it from the app's Install step)"
                )
            } else {
                format!("engine on PATH: {named} ({app_says})")
            }
        }
    });
    Ok(lines)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    Homebrew,
    ThisHome,
    RecordMismatch,
    NotRecorded,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Health {
    pub version: Option<String>,
    pub standing: Standing,
    pub unfinished: Option<Phase>,
    pub app_contract: Option<u32>,
}

pub fn health(paths: &Paths, tools: &dyn Tools) -> Option<Health> {
    let app = paths.app();
    if !swap::exists(&app) {
        return None;
    }
    let standing = if homebrew_owns(paths) {
        Standing::Homebrew
    } else {
        match record::read(&paths.home) {
            Some(r)
                if r.path == app
                    && record::binary_sha256(&app).as_deref() == Some(&r.binary_sha256) =>
            {
                Standing::ThisHome
            }
            Some(r) if r.path == app => Standing::RecordMismatch,
            _ => Standing::NotRecorded,
        }
    };
    Some(Health {
        version: installed_version(paths, tools),
        standing,
        unfinished: swap::read_journal(paths).ok().flatten().map(|j| j.phase),
        app_contract: tools
            .plist_read(&trust::info_plist(&app), KEY_CONTRACT)
            .and_then(|text| text.parse().ok()),
    })
}
