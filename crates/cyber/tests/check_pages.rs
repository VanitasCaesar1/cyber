use std::fs;
use std::path::Path;

use cyber_core::lessons::checks::{page, KINDS};

fn pages() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/checks"))
}

#[test]
fn every_kind_has_a_page_that_shows_each_of_its_templates() {
    let index = fs::read_to_string(pages().join("README.md")).unwrap();
    for kind in KINDS {
        let file = format!("{}.md", kind.name);
        let text = fs::read_to_string(pages().join(&file))
            .unwrap_or_else(|e| panic!("docs/checks/{file}: {e}"));
        assert!(
            text.starts_with(&format!("# {}\n", kind.name)),
            "docs/checks/{file} starts with its kind's name"
        );
        assert!(
            index.contains(&format!("({file})")),
            "docs/checks/README.md links {file}"
        );
        for template in kind.templates {
            assert!(
                text.contains(&format!("\n{}\n```", template.text)),
                "docs/checks/{file} shows the {} template as the code has it:\n{}",
                template.ecosystem,
                template.text
            );
        }
        for (name, _) in kind.params {
            assert!(
                text.contains(&format!("`{name}`")),
                "docs/checks/{file} names the parameter {name}"
            );
        }
        assert!(page(kind.name)
            .unwrap()
            .ends_with(&format!("/docs/checks/{file}")));
    }
    let listed = fs::read_dir(pages())
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.ends_with(".md") && n != "README.md")
        .count();
    assert_eq!(listed, KINDS.len(), "one page per kind, and no other");
}
