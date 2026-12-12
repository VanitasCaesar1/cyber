use crate::hook_log::LoggedLoadoutVia;

pub const LOADOUT_VAR: &str = "CYBER_LOADOUT";
pub const HASH_VAR: &str = "CYBER_LOADOUT_HASH";
pub const VIA_VAR: &str = "CYBER_LOADOUT_VIA";
pub const LAUNCHED_VAR: &str = "CYBER_LAUNCHED";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launched {
    pub loadout: String,
    pub hash: String,
    pub via: LoggedLoadoutVia,
}

pub fn from_env(
    get: impl Fn(&str) -> Option<String>,
    parent: Option<u32>,
    grandparent: impl FnOnce() -> Option<u32>,
) -> Option<Launched> {
    let launched: u32 = get(LAUNCHED_VAR)?.trim().parse().ok()?;
    let near = Some(launched) == parent || (parent.is_some() && grandparent() == Some(launched));
    if !near {
        return None;
    }
    let loadout = get(LOADOUT_VAR)?;
    let hash = get(HASH_VAR)?;
    let via = match get(VIA_VAR)?.as_str() {
        "flag" => LoggedLoadoutVia::Flag,
        "project" => LoggedLoadoutVia::Project,
        "profile" => LoggedLoadoutVia::Profile,
        _ => return None,
    };
    let hex = hash.len() == 64 && hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    (super::valid_name(&loadout) && hex).then_some(Launched { loadout, hash, via })
}

pub fn parent_of(pid: u32) -> Option<u32> {
    #[cfg(target_os = "linux")]
    {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        let after_name = &stat[stat.rfind(')')? + 1..];
        after_name.split_whitespace().nth(1)?.parse().ok()
    }
    #[cfg(target_os = "macos")]
    {
        // SAFETY: `proc_bsdinfo` is plain integers and byte arrays, for which all
        // zeroes is a valid value.
        let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
        // SAFETY: proc_pidinfo writes at most `size` bytes into `info`, which has room.
        let got = unsafe {
            libc::proc_pidinfo(
                pid as libc::c_int,
                libc::PROC_PIDTBSDINFO,
                0,
                (&mut info as *mut libc::proc_bsdinfo).cast(),
                size,
            )
        };
        (got == size).then_some(info.pbi_ppid)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = pid;
        None
    }
}
