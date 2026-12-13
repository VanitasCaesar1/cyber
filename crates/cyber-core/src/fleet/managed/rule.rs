use std::ffi::{CStr, CString, OsString};
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};

use super::{Env, Paths, Refusal, SYSTEM_LINKS};

const PASSWD_BUFFER: usize = 1 << 14;
const PASSWD_BUFFER_MAX: usize = 1 << 20;

pub(crate) fn geteuid() -> u32 {
    // SAFETY: geteuid has no preconditions and cannot fail.
    unsafe { libc::geteuid() }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub uid: u32,
    pub home: PathBuf,
}

pub trait Accounts {
    fn lookup(&self, name: &str) -> Option<Account>;
}

pub struct SystemAccounts;

impl Accounts for SystemAccounts {
    fn lookup(&self, name: &str) -> Option<Account> {
        let name = CString::new(name).ok()?;
        let mut size = PASSWD_BUFFER;
        loop {
            // SAFETY: passwd is plain integers and pointers, for which all-zero is valid.
            let mut entry: libc::passwd = unsafe { std::mem::zeroed() };
            let mut buffer = vec![0u8; size];
            let mut found: *mut libc::passwd = std::ptr::null_mut();
            // SAFETY: every pointer is valid for the call: the name is a C string, the entry and
            // result slot are locals, and the buffer is `size` bytes long.
            let rc = unsafe {
                libc::getpwnam_r(
                    name.as_ptr(),
                    &mut entry,
                    buffer.as_mut_ptr().cast(),
                    buffer.len(),
                    &mut found,
                )
            };
            if rc == libc::ERANGE && size < PASSWD_BUFFER_MAX {
                size *= 2;
                continue;
            }
            if rc != 0 || found.is_null() || entry.pw_dir.is_null() {
                return None;
            }
            // SAFETY: getpwnam_r succeeded, so pw_dir points to a NUL-terminated string in
            // `buffer`, which is still alive.
            let dir = unsafe { CStr::from_ptr(entry.pw_dir) };
            let home = PathBuf::from(OsString::from(std::ffi::OsStr::from_bytes(dir.to_bytes())));
            return Some(Account {
                uid: entry.pw_uid,
                home,
            });
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Target,
    Binary,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Checked {
    pub exists: bool,
    pub missing: Vec<PathBuf>,
}

fn trusted_folder(path: &Path, meta: &fs::Metadata, env: Env) -> Result<(), Refusal> {
    if meta.uid() != env.trusted_owner || meta.mode() & 0o022 != 0 {
        return Err(Refusal::WritableFolder(path.to_path_buf()));
    }
    Ok(())
}

fn folder(path: &Path, env: Env) -> Result<(), Refusal> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => trusted_folder(path, &meta, env),
        Ok(meta) if meta.file_type().is_symlink() => Err(Refusal::Symlink(path.to_path_buf())),
        _ => Err(Refusal::WritableFolder(path.to_path_buf())),
    }
}

fn is_system_link(
    paths: &Paths,
    env: Env,
    at: &Path,
    name: &std::ffi::OsStr,
    meta: &fs::Metadata,
) -> bool {
    paths.system_links
        && at == paths.root
        && SYSTEM_LINKS
            .iter()
            .any(|link| std::ffi::OsStr::new(link) == name)
        && meta.uid() == env.trusted_owner
        && fs::read_link(paths.root.join(name))
            .is_ok_and(|to| to == Path::new("private").join(name))
}

pub(crate) fn check(
    paths: &Paths,
    env: Env,
    target: &Path,
    kind: Kind,
) -> Result<Checked, Refusal> {
    let refuse_outside = || match kind {
        Kind::Binary => Refusal::WritableBinary(target.to_path_buf()),
        Kind::Target => Refusal::WritableFolder(target.to_path_buf()),
    };
    let rel = target
        .strip_prefix(&paths.root)
        .map_err(|_| refuse_outside())?;
    let mut stack: Vec<OsString> = rel
        .components()
        .filter_map(|c| match c {
            std::path::Component::Normal(n) => Some(n.to_os_string()),
            _ => None,
        })
        .collect();
    if stack.is_empty()
        || rel
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        return Err(refuse_outside());
    }
    stack.reverse();
    folder(&paths.root, env)?;
    let mut current = paths.root.clone();
    let mut missing = Vec::new();
    let mut absent = false;
    while let Some(name) = stack.pop() {
        let last = stack.is_empty();
        let next = current.join(&name);
        if absent {
            if !last {
                missing.push(next.clone());
            }
            current = next;
            continue;
        }
        let meta = match fs::symlink_metadata(&next) {
            Ok(meta) => meta,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                if kind == Kind::Binary {
                    return Err(Refusal::WritableBinary(target.to_path_buf()));
                }
                absent = true;
                if !last {
                    missing.push(next.clone());
                }
                current = next;
                continue;
            }
            Err(_) => return Err(Refusal::WritableFolder(next)),
        };
        if meta.file_type().is_symlink() {
            if !last && is_system_link(paths, env, &current, &name, &meta) {
                stack.push(name);
                stack.push(OsString::from("private"));
                continue;
            }
            return Err(Refusal::Symlink(next));
        }
        if last {
            if !meta.is_file() {
                return Err(match kind {
                    Kind::Binary => Refusal::WritableBinary(next),
                    Kind::Target => Refusal::ForeignFile(next),
                });
            }
            if kind == Kind::Binary && (meta.uid() != env.trusted_owner || meta.mode() & 0o022 != 0)
            {
                return Err(Refusal::WritableBinary(next));
            }
            return Ok(Checked {
                exists: true,
                missing,
            });
        }
        if !meta.is_dir() {
            return Err(Refusal::ForeignFile(next));
        }
        trusted_folder(&next, &meta, env)?;
        current = next;
    }
    Ok(Checked {
        exists: false,
        missing,
    })
}
