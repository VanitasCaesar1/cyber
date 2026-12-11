use std::sync::Mutex;

use objc2_foundation::NSError;
use objc2_service_management::{SMAppService, SMAppServiceStatus};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Off,
    On,
    NeedsApproval,
    NotFound,
}

impl Status {
    pub fn is_on(self) -> bool {
        matches!(self, Status::On | Status::NeedsApproval)
    }
}

pub trait LoginItem: Send + Sync {
    fn status(&self) -> Status;
    fn set(&self, on: bool) -> Result<(), String>;
}

pub struct MainApp;

fn say(error: &NSError) -> String {
    error.localizedDescription().to_string()
}

impl LoginItem for MainApp {
    fn status(&self) -> Status {
        let service = unsafe { SMAppService::mainAppService() };
        let status = unsafe { service.status() };
        if status == SMAppServiceStatus::Enabled {
            Status::On
        } else if status == SMAppServiceStatus::RequiresApproval {
            Status::NeedsApproval
        } else if status == SMAppServiceStatus::NotFound {
            Status::NotFound
        } else {
            Status::Off
        }
    }

    fn set(&self, on: bool) -> Result<(), String> {
        let service = unsafe { SMAppService::mainAppService() };
        let done = if on {
            unsafe { service.registerAndReturnError() }
        } else {
            unsafe { service.unregisterAndReturnError() }
        };
        done.map_err(|e| say(&e))
    }
}

pub struct Memory {
    status: Mutex<Status>,
    refusal: Mutex<Option<String>>,
    delay: std::time::Duration,
}

impl Memory {
    pub fn new(status: Status) -> Memory {
        Memory {
            status: Mutex::new(status),
            refusal: Mutex::new(None),
            delay: std::time::Duration::ZERO,
        }
    }

    pub fn refusing(self, why: &str) -> Memory {
        if let Ok(mut r) = self.refusal.lock() {
            *r = Some(why.to_owned());
        }
        self
    }

    pub fn slow(mut self, delay: std::time::Duration) -> Memory {
        self.delay = delay;
        self
    }

    pub fn allow(&self) {
        if let Ok(mut r) = self.refusal.lock() {
            *r = None;
        }
    }
}

impl LoginItem for Memory {
    fn status(&self) -> Status {
        self.status.lock().map_or(Status::Off, |s| *s)
    }

    fn set(&self, on: bool) -> Result<(), String> {
        std::thread::sleep(self.delay);
        if let Some(why) = self.refusal.lock().ok().and_then(|r| r.clone()) {
            return Err(why);
        }
        if let Ok(mut s) = self.status.lock() {
            *s = if on { Status::On } else { Status::Off };
        }
        Ok(())
    }
}

pub fn why_sentence(detail: &str) -> String {
    let first = detail.trim().trim_end_matches('.');
    if first.is_empty() {
        "macOS did not say why".to_owned()
    } else {
        first.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approval_still_counts_as_on() {
        assert!(Status::On.is_on());
        assert!(Status::NeedsApproval.is_on());
        assert!(!Status::Off.is_on());
        assert!(!Status::NotFound.is_on());
    }

    #[test]
    fn a_memory_item_registers_and_refuses_on_demand() {
        let m = Memory::new(Status::Off).refusing("not allowed");
        assert_eq!(m.set(true), Err("not allowed".to_owned()));
        assert_eq!(m.status(), Status::Off);
        m.allow();
        assert_eq!(m.set(true), Ok(()));
        assert_eq!(m.status(), Status::On);
    }
}
