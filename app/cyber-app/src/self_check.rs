use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use crate::onboard::ONBOARD_CONTRACT;
use crate::run::plist_value;
use crate::ui::icons::drawings;

const BUNDLE_ID: &str = "dev.cyber.app";
const HELPER: &str = "Contents/Helpers/cyber";

pub fn run(bundle: &Path) -> Result<String, String> {
    let fonts = fonts()?;
    let icons = icons()?;
    info_plist(&bundle.join("Contents/Info.plist"))?;
    icns(&bundle.join("Contents/Resources/Cyber.icns"))?;
    helper(&bundle.join(HELPER))?;
    Ok(format!(
        "self-check ok: {fonts} fonts, {icons} icons, contract {ONBOARD_CONTRACT}"
    ))
}

fn fonts() -> Result<usize, String> {
    for (file, bytes) in crate::FONT_FILES.iter().zip(crate::FONTS) {
        let parses = skrifa::FontRef::new(bytes).is_ok_and(|font| {
            use skrifa::raw::TableProvider;
            font.head().is_ok()
        });
        if !parses {
            return Err(format!("font {file} does not parse"));
        }
    }
    Ok(crate::FONTS.len())
}

fn icons() -> Result<usize, String> {
    let options = usvg::Options::default();
    let mut count = 0;
    for svg in drawings() {
        if usvg::Tree::from_str(svg.body, &options).is_err() {
            return Err(format!("icon {} does not parse", svg.name));
        }
        count += 1;
    }
    Ok(count)
}

fn expect(plist: &Path, key: &str, want: &str) -> Result<(), String> {
    match plist_value(plist, key) {
        Some(found) if found == want => Ok(()),
        Some(found) => Err(format!("Info.plist {key} is {found}, expected {want}")),
        None => Err(format!("Info.plist has no {key}")),
    }
}

fn info_plist(plist: &Path) -> Result<(), String> {
    expect(plist, "CFBundleIdentifier", BUNDLE_ID)?;
    expect(plist, "CyberOnboardContract", &ONBOARD_CONTRACT.to_string())?;
    match plist_value(plist, "CyberSelfCheck") {
        Some(_) => Ok(()),
        None => Err("Info.plist has no CyberSelfCheck".to_string()),
    }
}

fn icns(path: &Path) -> Result<(), String> {
    let mut head = [0u8; 4];
    let read = std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut head))
        .is_ok();
    if read && &head == b"icns" {
        Ok(())
    } else {
        Err("Cyber.icns is not an icns file".to_string())
    }
}

fn helper(path: &Path) -> Result<(), String> {
    let meta = std::fs::metadata(path)
        .ok()
        .filter(|m| m.is_file())
        .ok_or_else(|| format!("no engine at {HELPER}"))?;
    if meta.permissions().mode() & 0o111 == 0 {
        return Err(format!("{HELPER} is not executable"));
    }
    Ok(())
}
