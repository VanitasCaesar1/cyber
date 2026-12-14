#![allow(clippy::disallowed_methods)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use cyber_app::onboard::ONBOARD_CONTRACT;
use cyber_app::self_check;

struct Bundle {
    _tmp: tempfile::TempDir,
    root: PathBuf,
}

fn plist(id: &str, contract: &str, self_check_key: bool) -> String {
    let marker = if self_check_key {
        "  <key>CyberSelfCheck</key><integer>1</integer>\n"
    } else {
        ""
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\">\n<dict>\n  \
         <key>CFBundleIdentifier</key><string>{id}</string>\n  \
         <key>CFBundleShortVersionString</key><string>0.0.0-pr</string>\n  \
         <key>CyberOnboardContract</key><integer>{contract}</integer>\n{marker}</dict>\n</plist>\n"
    )
}

fn good_plist() -> String {
    plist("dev.cyber.app", &ONBOARD_CONTRACT.to_string(), true)
}

fn bundle(info: &str) -> Bundle {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("Cyber.app");
    for dir in ["MacOS", "Resources", "Helpers"] {
        fs::create_dir_all(root.join("Contents").join(dir)).unwrap();
    }
    fs::write(root.join("Contents/Info.plist"), info).unwrap();
    fs::write(
        root.join("Contents/Resources/Cyber.icns"),
        b"icns\0\0\0\x10",
    )
    .unwrap();
    let helper = root.join("Contents/Helpers/cyber");
    fs::write(&helper, "#!/bin/sh\n").unwrap();
    fs::set_permissions(&helper, fs::Permissions::from_mode(0o755)).unwrap();
    Bundle { _tmp: tmp, root }
}

fn run(b: &Bundle) -> Result<String, String> {
    self_check::run(&b.root)
}

fn fails_with(b: &Bundle, what: &str) {
    assert_eq!(run(b).expect_err("the self-check should fail"), what);
}

fn at(b: &Bundle, rel: &str) -> PathBuf {
    b.root.join(rel)
}

#[test]
fn a_whole_bundle_passes_and_counts_what_it_checked() {
    let b = bundle(&good_plist());
    let line = run(&b).unwrap();
    assert!(
        line.starts_with("self-check ok: 5 fonts, ") && line.contains(" icons, contract "),
        "{line}"
    );
    assert!(
        line.ends_with(&format!("contract {ONBOARD_CONTRACT}")),
        "{line}"
    );
    assert!(!line.contains('\n'));
}

#[test]
fn a_missing_helper_fails() {
    let b = bundle(&good_plist());
    fs::remove_file(at(&b, "Contents/Helpers/cyber")).unwrap();
    fails_with(&b, "no engine at Contents/Helpers/cyber");
}

#[test]
fn a_helper_that_is_not_executable_fails() {
    let b = bundle(&good_plist());
    fs::set_permissions(
        at(&b, "Contents/Helpers/cyber"),
        fs::Permissions::from_mode(0o644),
    )
    .unwrap();
    fails_with(&b, "Contents/Helpers/cyber is not executable");
}

#[test]
fn a_contract_that_differs_from_the_apps_fails() {
    let other = (ONBOARD_CONTRACT + 1).to_string();
    let b = bundle(&plist("dev.cyber.app", &other, true));
    fails_with(
        &b,
        &format!("Info.plist CyberOnboardContract is {other}, expected {ONBOARD_CONTRACT}"),
    );
}

#[test]
fn a_missing_contract_key_fails() {
    let b = bundle(&good_plist().replace("CyberOnboardContract", "CyberOther"));
    fails_with(&b, "Info.plist has no CyberOnboardContract");
}

#[test]
fn a_missing_self_check_key_fails() {
    let b = bundle(&plist(
        "dev.cyber.app",
        &ONBOARD_CONTRACT.to_string(),
        false,
    ));
    fails_with(&b, "Info.plist has no CyberSelfCheck");
}

#[test]
fn another_bundle_identifier_fails() {
    let b = bundle(&plist("dev.other.app", &ONBOARD_CONTRACT.to_string(), true));
    fails_with(
        &b,
        "Info.plist CFBundleIdentifier is dev.other.app, expected dev.cyber.app",
    );
}

#[test]
fn a_missing_info_plist_fails() {
    let b = bundle(&good_plist());
    fs::remove_file(at(&b, "Contents/Info.plist")).unwrap();
    fails_with(&b, "Info.plist has no CFBundleIdentifier");
}

#[test]
fn a_pull_request_version_is_not_compared() {
    let b = bundle(&good_plist());
    assert!(run(&b).is_ok());
}

#[test]
fn an_icon_file_that_is_not_an_icns_fails() {
    let b = bundle(&good_plist());
    fs::write(at(&b, "Contents/Resources/Cyber.icns"), b"PNG\0not an icns").unwrap();
    fails_with(&b, "Cyber.icns is not an icns file");
}

#[test]
fn a_missing_icon_file_fails() {
    let b = bundle(&good_plist());
    fs::remove_file(at(&b, "Contents/Resources/Cyber.icns")).unwrap();
    fails_with(&b, "Cyber.icns is not an icns file");
}

#[test]
fn every_compiled_in_font_has_a_file_name() {
    assert_eq!(cyber_app::FONT_FILES.len(), cyber_app::FONTS.len());
    assert!(cyber_app::FONT_FILES.iter().all(|f| f.ends_with(".ttf")));
}

#[test]
fn the_check_writes_nothing_into_the_bundle() {
    let b = bundle(&good_plist());
    let before = listing(&b.root);
    run(&b).unwrap();
    assert_eq!(listing(&b.root), before);
}

fn listing(dir: &Path) -> Vec<(PathBuf, u64)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).unwrap().flatten() {
            let meta = fs::symlink_metadata(e.path()).unwrap();
            if meta.is_dir() {
                stack.push(e.path());
            } else {
                out.push((e.path(), meta.len()));
            }
        }
    }
    out.sort();
    out
}
