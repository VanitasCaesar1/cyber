use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn walk(root: &Path, dir: &Path, found: &mut Vec<(String, PathBuf)>) {
    let mut entries: Vec<fs::DirEntry> = fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("reading {}: {e}", dir.display()))
        .map(|entry| entry.unwrap_or_else(|e| panic!("reading {}: {e}", dir.display())))
        .collect();
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let path = entry.path();
        let kind = entry
            .file_type()
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        if kind.is_dir() {
            walk(root, &path, found);
        } else if kind.is_file() {
            let relative = path
                .strip_prefix(root)
                .expect("an entry is below the loadouts folder");
            let parts: Vec<&str> = relative
                .components()
                .map(|part| {
                    part.as_os_str()
                        .to_str()
                        .unwrap_or_else(|| panic!("{}: not UTF-8", path.display()))
                })
                .collect();
            let relative = parts.join("/");
            if relative != "README.md" {
                found.push((relative, path));
            }
        } else {
            panic!("{}: not a regular file or directory", path.display());
        }
    }
}

fn main() {
    println!("cargo:rerun-if-changed=../../loadouts");
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets it"));
    let root = manifest.join("../../loadouts");
    let mut found = Vec::new();
    if root.is_dir() {
        let root = root
            .canonicalize()
            .unwrap_or_else(|e| panic!("{}: {e}", root.display()));
        walk(&root, &root, &mut found);
    }
    let mut source = String::from("pub static FIRST_PARTY: &[(&str, &[u8])] = &[\n");
    for (relative, path) in &found {
        let absolute = path
            .to_str()
            .unwrap_or_else(|| panic!("{}: not UTF-8", path.display()));
        source.push_str(&format!(
            "    ({relative:?}, include_bytes!({absolute:?})),\n"
        ));
    }
    source.push_str("];\n");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets it")).join("first_party.rs");
    fs::write(&out, source).unwrap_or_else(|e| panic!("writing {}: {e}", out.display()));
}
