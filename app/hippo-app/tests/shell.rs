//! The window, headless: the same view the window draws, run in Rune's headless runtime,
//! with assertions on its accessibility tree (desktop.md, "Checked without a person").

use hippo_app::{State, view};
use rune::{Env, Runtime};
use serde_json::Value;

fn runtime(dark: bool) -> Runtime<State> {
    let env = Env {
        system_dark: dark,
        scale: 2.0,
    };
    let mut rt = Runtime::new(State::default(), view, (1100.0, 720.0), env);
    rt.frame(0.0);
    rt
}

/// Every node of the accessibility tree, depth first.
fn nodes(tree: &Value) -> Vec<&Value> {
    let mut out = vec![tree];
    if let Some(children) = tree["children"].as_array() {
        for child in children {
            out.extend(nodes(child));
        }
    }
    out
}

fn named<'a>(tree: &'a Value, role: &str, name: &str) -> Option<&'a Value> {
    nodes(tree)
        .into_iter()
        .find(|n| n["role"] == role && n["name"] == name)
}

#[test]
fn the_window_builds_in_both_appearances_with_the_top_bar() {
    for dark in [true, false] {
        let rt = runtime(dark);
        let tree = rt.accessibility_json();
        let group = nodes(&tree)
            .into_iter()
            .find(|n| n["name"] == "Sections")
            .expect("the section capsule");
        let sections: Vec<&str> = group["children"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|c| c["name"].as_str())
            .collect();
        assert_eq!(
            sections,
            ["Home", "Memory", "Activity", "Settings"],
            "dark={dark}"
        );
        assert!(
            named(&tree, "button", "Search").is_some(),
            "the search button has a name, dark={dark}"
        );
        assert!(
            named(&tree, "button", "Needs you").is_some(),
            "the bell has a name, dark={dark}"
        );
    }
}

#[test]
fn every_control_has_an_accessible_name() {
    for dark in [true, false] {
        let tree = runtime(dark).accessibility_json();
        for n in nodes(&tree) {
            let role = n["role"].as_str().unwrap_or("");
            if ["button", "switch", "radio-button", "link"].contains(&role) {
                let name = n["name"].as_str().unwrap_or("");
                assert!(!name.is_empty(), "a {role} has no name: {n}");
            }
        }
    }
}

#[test]
fn a_section_opens_from_the_capsule() {
    let mut rt = runtime(true);
    rt.click("segment1");
    rt.frame(1.0 / 60.0);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.section, hippo_app::shell::Section::Memory);
    assert!(
        rt.find("placeholder/memory").is_some(),
        "Memory's tile is on screen"
    );
    assert!(rt.find("home/loading").is_none(), "and Home is gone");
}
