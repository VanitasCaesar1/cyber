use std::path::Path;

use super::{row, Check, Status};
use crate::app_install::{Health, Standing};

pub(super) type Probe = Box<dyn Fn(&Path) -> Option<Health>>;

#[cfg(target_os = "macos")]
pub(super) fn system_probe() -> Probe {
    Box::new(|home| {
        let paths = crate::app_install::Paths::system(home);
        crate::app_install::health(&paths, &crate::app_install::SystemTools)
    })
}

pub(super) fn check(health: &Health, own_contract: u32) -> Check {
    let version = health.version.as_deref().unwrap_or("of unknown version");
    let owner = match health.standing {
        Standing::Homebrew => "installed by Homebrew",
        Standing::ThisHome => "installed by cyber app install",
        Standing::RecordMismatch => {
            "the app is not the one cyber app install recorded (it changed after the record was written)"
        }
        Standing::NotRecorded => "not installed by cyber app install from this home",
    };
    let mut detail = format!("Cyber {version}, {owner}");
    let mut status = Status::Ok;
    if health.standing == Standing::RecordMismatch {
        status = Status::Warn;
    }
    if let Some(phase) = health.unfinished {
        status = Status::Warn;
        detail.push_str(&format!(
            "; a cyber app command left a change unfinished ({}), and the next cyber app command finishes it",
            phase.name()
        ));
    }
    if let Some(app) = health.app_contract.filter(|app| own_contract < *app) {
        detail.push_str(&format!(
            "; this engine speaks contract {own_contract}, the app's is {app}; update it from the app's Install step"
        ));
    }
    row("app", status, detail)
}

pub(super) fn rows(probe: Option<&Probe>, home: &Path) -> Option<Check> {
    let health = probe?(home)?;
    Some(check(&health, crate::onboard::CONTRACT))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{check, rows, Probe};
    use crate::app_install::{Health, Phase, Standing};
    use crate::doctor::Status;

    fn health(standing: Standing) -> Health {
        Health {
            version: Some("1.2.0".to_owned()),
            standing,
            unfinished: None,
            app_contract: Some(9),
        }
    }

    #[test]
    fn an_app_cyber_installed_is_ok_and_names_its_version() {
        let row = check(&health(Standing::ThisHome), 9);
        assert_eq!(row.name, "app");
        assert_eq!(row.status, Status::Ok);
        assert_eq!(row.detail, "Cyber 1.2.0, installed by cyber app install");
    }

    #[test]
    fn homebrew_and_unrecorded_apps_are_named_without_a_warning() {
        let row = check(&health(Standing::Homebrew), 9);
        assert_eq!(row.status, Status::Ok);
        assert_eq!(row.detail, "Cyber 1.2.0, installed by Homebrew");
        let row = check(&health(Standing::NotRecorded), 9);
        assert_eq!(row.status, Status::Ok);
        assert!(row.detail.contains("not installed by cyber app install"));
    }

    #[test]
    fn a_record_that_no_longer_matches_the_app_is_a_warning() {
        let row = check(&health(Standing::RecordMismatch), 9);
        assert_eq!(row.status, Status::Warn);
        assert!(row.detail.contains("changed after the record was written"));
    }

    #[test]
    fn an_unfinished_change_is_a_warning_that_names_its_phase() {
        let mut h = health(Standing::ThisHome);
        h.unfinished = Some(Phase::Swapped);
        let row = check(&h, 9);
        assert_eq!(row.status, Status::Warn);
        assert!(
            row.detail.contains("unfinished (swapped)"),
            "{}",
            row.detail
        );
    }

    #[test]
    fn a_lower_engine_contract_is_a_note_not_a_warning() {
        let row = check(&health(Standing::ThisHome), 8);
        assert_eq!(row.status, Status::Ok);
        assert!(row.detail.ends_with(
            "this engine speaks contract 8, the app's is 9; update it from the app's Install step"
        ));
        let row = check(&health(Standing::ThisHome), 10);
        assert!(!row.detail.contains("contract"));
    }

    #[test]
    fn there_is_no_row_without_an_app_or_without_a_probe() {
        let none: Probe = Box::new(|_| None);
        assert!(rows(Some(&none), Path::new("/x")).is_none());
        assert!(rows(None, Path::new("/x")).is_none());
        let some: Probe = Box::new(|_| Some(health(Standing::ThisHome)));
        assert!(rows(Some(&some), Path::new("/x")).is_some());
    }
}
