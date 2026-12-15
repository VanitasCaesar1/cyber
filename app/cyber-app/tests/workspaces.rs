#![allow(clippy::disallowed_methods)]

use std::path::{Path, PathBuf};

use cyber_app::data::{self, FolderState, Reach};
use cyber_app::home::Tab;
use cyber_app::loadout_edit::Person;
use cyber_app::memory::Phase;
use cyber_app::settings_view::Pane;
use cyber_app::shell::Section;
use cyber_app::ui::state::Loadable;
use cyber_app::{State, view};
use cyber_core::config::Config;
use cyber_core::hooks::AgentDirs;
use cyber_core::lessons::Lesson;
use rune::{Env, Runtime};
use serde_json::Value;
use time::macros::datetime;

const ACME_ID: &str = "01J00000000000000000000W01";
const BETA_ID: &str = "01J00000000000000000000W02";

struct World {
    _tmp: tempfile::TempDir,
    home: PathBuf,
    acme: PathBuf,
    beta: PathBuf,
}

fn notes_folder(root: &Path, name: &str, id: &str) -> PathBuf {
    let dir = root.join(name);
    std::fs::create_dir_all(dir.join(".cyber")).unwrap();
    std::fs::write(
        dir.join(".cyber/cyber.toml"),
        format!(
            "notes_dir = \"brain\"\nentry_note = \"brain/START HERE.md\"\nworkspace_id = \"{id}\"\n"
        ),
    )
    .unwrap();
    dir
}

fn world(config: impl FnOnce(&Path, &Path) -> String) -> World {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let acme = notes_folder(tmp.path(), "acme", ACME_ID);
    let beta = notes_folder(tmp.path(), "beta", BETA_ID);
    std::fs::write(home.join("config.toml"), config(&acme, &beta)).unwrap();
    World {
        _tmp: tmp,
        home,
        acme,
        beta,
    }
}

fn two_workspaces() -> World {
    world(|acme, beta| {
        format!(
            "transcript_roots = []\nworkspace = \"{}\"\n\n[[workspaces]]\npath = \"{}\"\n",
            acme.display(),
            beta.display()
        )
    })
}

fn lesson(id: &str, links: Value, note: Option<&str>) -> Lesson {
    let at = "2026-12-08T10:00:00Z";
    let mut record = serde_json::json!({
        "id": id,
        "kind": "correction",
        "key": format!("k-{id}"),
        "title": format!("Rule {id}"),
        "rule": "Say what you left out.",
        "target": note.map(|n| serde_json::json!({"note": n})),
        "evidence": [],
        "seen": {"sessions": 2, "profiles": [], "first": at, "last": at},
        "status": "kept",
        "kept": {"at": at, "receipt": "01J00000000000000000000RC1", "edited": false},
        "created": at,
        "updated": at,
    });
    record
        .as_object_mut()
        .unwrap()
        .extend(links.as_object().unwrap().clone());
    serde_json::from_value(record).expect("a lesson record")
}

fn save_rules(home: &Path) {
    let rules = [
        (
            "01J00000000000000000000R01",
            serde_json::json!({"scope": "machine"}),
            None,
        ),
        (
            "01J00000000000000000000R02",
            serde_json::json!({"scope": "repository", "repository": "github.com/acme/api"}),
            None,
        ),
        (
            "01J00000000000000000000R03",
            serde_json::json!({"scope": "workspace", "workspace": BETA_ID}),
            Some("Craft.md"),
        ),
        (
            "01J00000000000000000000R04",
            serde_json::json!({"scope": "workspace"}),
            Some("Craft.md"),
        ),
        (
            "01J00000000000000000000R05",
            serde_json::json!({"scope": "workspace", "workspace": "01J00000000000000000000W99"}),
            Some("Craft.md"),
        ),
        (
            "01J00000000000000000000R06",
            serde_json::json!({"scope": "somewhere-new"}),
            Some("Craft.md"),
        ),
    ];
    for (id, links, note) in rules {
        lesson(id, links, note).save(home).unwrap();
    }
}

fn load(w: &World) -> data::HomeData {
    data::load(
        &w.home,
        &AgentDirs::default(),
        datetime!(2026-12-10 12:00 UTC),
    )
    .unwrap()
}

fn reach_of(d: &data::Overview, id: &str) -> Reach {
    d.rules
        .kept
        .iter()
        .find(|r| r.id == id)
        .unwrap_or_else(|| panic!("{id} is kept"))
        .reach
        .clone()
}

#[test]
fn home_lists_every_workspace_with_its_folder_state() {
    let w = two_workspaces();
    std::fs::remove_dir_all(&w.beta).unwrap();
    let data = load(&w);
    let o = data.overview().unwrap();
    let names: Vec<(&str, FolderState)> = o
        .workspaces
        .iter()
        .map(|r| (r.name.as_str(), r.state))
        .collect();
    assert_eq!(
        names,
        [("acme", FolderState::Ready), ("beta", FolderState::Missing)]
    );
    assert_eq!(o.workspaces[0].path, w.acme);
    assert!(o.workspaces[0].from_key && !o.workspaces[1].from_key);
    assert_eq!(data.settings().unwrap().workspaces, o.workspaces);
}

#[test]
fn a_config_of_tables_alone_lists_its_workspaces() {
    let w = world(|acme, beta| {
        format!(
            "transcript_roots = []\n[[workspaces]]\npath = \"{}\"\n\n[[workspaces]]\npath = \"{}\"\n",
            acme.display(),
            beta.display()
        )
    });
    let data = load(&w);
    let o = data.overview().unwrap();
    assert_eq!(o.workspaces.len(), 2);
    assert!(o.workspaces.iter().all(|r| r.state == FolderState::Ready));
    assert!(o.workspaces.iter().all(|r| !r.from_key));
}

#[test]
fn two_folders_with_one_name_are_told_apart_by_their_parent() {
    let labels = data::workspace_labels(&[
        PathBuf::from("/Users/me/Code/notes"),
        PathBuf::from("/Volumes/Work/notes"),
        PathBuf::from("/Users/me/Code/beta"),
    ]);
    assert_eq!(labels, ["Code/notes", "Work/notes", "beta"]);
}

#[test]
fn each_rule_says_who_it_reaches() {
    let w = two_workspaces();
    save_rules(&w.home);
    let data = load(&w);
    let o = data.overview().unwrap();
    assert_eq!(reach_of(o, "01J00000000000000000000R01"), Reach::Everywhere);
    assert_eq!(
        reach_of(o, "01J00000000000000000000R02"),
        Reach::Repository("github.com/acme/api".to_owned())
    );
    assert_eq!(
        reach_of(o, "01J00000000000000000000R03"),
        Reach::Workspace("beta".to_owned())
    );
    assert_eq!(
        reach_of(o, "01J00000000000000000000R04"),
        Reach::Workspace("acme".to_owned())
    );
    assert_eq!(
        reach_of(o, "01J00000000000000000000R05"),
        Reach::NoWorkspace
    );
    assert_eq!(reach_of(o, "01J00000000000000000000R06"), Reach::Unknown);
    let beta = o
        .rules
        .kept
        .iter()
        .find(|r| r.id == "01J00000000000000000000R03")
        .unwrap();
    assert_eq!(beta.note_root.as_deref(), Some(w.beta.as_path()));
}

#[test]
fn a_note_rule_with_no_workspace_key_reaches_no_session_until_one_is_listed() {
    let w = world(|acme, _| {
        format!(
            "transcript_roots = []\n[[workspaces]]\npath = \"{}\"\n",
            acme.display()
        )
    });
    save_rules(&w.home);
    let data = load(&w);
    assert_eq!(
        reach_of(data.overview().unwrap(), "01J00000000000000000000R04"),
        Reach::NoWorkspace
    );
}

#[test]
fn a_note_rule_is_written_into_the_workspace_it_belongs_to() {
    let w = two_workspaces();
    let cfg = Config::load_quiet_in(&w.home).unwrap();
    let key_workspace = cyber_core::config::Workspace::load_optional_read_only(&cfg).unwrap();
    let note = |links: Value| lesson("01J00000000000000000000R07", links, Some("Craft.md"));
    let root = |l: &Lesson| {
        cyber_app::actions::workspace_for(&cfg, l, key_workspace.clone()).map(|ws| ws.root)
    };
    assert_eq!(
        root(&note(
            serde_json::json!({"scope": "workspace", "workspace": BETA_ID})
        )),
        Some(w.beta.clone())
    );
    assert_eq!(
        root(&note(serde_json::json!({"scope": "workspace"}))),
        Some(w.acme.clone())
    );
    let person = lesson(
        "01J00000000000000000000R08",
        serde_json::json!({"scope": "machine"}),
        None,
    );
    assert_eq!(root(&person), Some(w.acme.clone()));
}

fn runtime(w: &World, section: Section, tab: Option<Tab>) -> Runtime<State> {
    let mut s = State {
        home: w.home.clone(),
        dirs: AgentDirs::default(),
        person: Person::present(),
        section,
        pane: Pane::Advanced,
        ..State::default()
    };
    s.data = Loadable::Ready(load(w));
    s.sync_map();
    s.home_view.tab = tab;
    s.memory.phase = Some(Phase::InUse);
    let mut rt = Runtime::new(
        s,
        view,
        (1280.0, 760.0),
        Env {
            system_dark: true,
            scale: 1.0,
        },
    );
    rt.on_key = cyber_app::spec().on_key;
    rt.frame(0.0);
    rt.frame(1.0);
    rt
}

fn nodes(tree: &Value) -> Vec<&Value> {
    let mut out = vec![tree];
    for child in tree["children"].as_array().into_iter().flatten() {
        out.extend(nodes(child));
    }
    out
}

fn has_key(rt: &Runtime<State>, key: &str) -> bool {
    nodes(&rt.accessibility_json())
        .iter()
        .any(|n| n["key"] == key)
}

fn says(rt: &Runtime<State>, words: &str) -> bool {
    nodes(&rt.accessibility_json()).iter().any(|n| {
        ["name", "label", "value"]
            .iter()
            .any(|f| n[*f].as_str().is_some_and(|t| t.contains(words)))
    })
}

#[test]
fn home_offers_the_workspaces_tab_for_two_workspaces_and_for_none_but_not_for_one() {
    let two = two_workspaces();
    let rt = runtime(&two, Section::Home, Some(Tab::Workspaces));
    assert!(has_key(&rt, "home/tab/workspaces"));
    assert!(has_key(&rt, "workspace/0") && has_key(&rt, "workspace/1"));
    assert!(says(&rt, "acme"), "the first card names its workspace");

    let none = world(|_, _| "transcript_roots = []\n".to_owned());
    let rt = runtime(&none, Section::Home, Some(Tab::Workspaces));
    assert!(has_key(&rt, "home/tab/workspaces"));
    assert!(has_key(&rt, "state/workspace/none"));
    assert!(says(&rt, "No workspace is set up yet"));

    let one = world(|acme, _| {
        format!(
            "transcript_roots = []\nworkspace = \"{}\"\n",
            acme.display()
        )
    });
    let rt = runtime(&one, Section::Home, Some(Tab::Workspaces));
    assert!(!has_key(&rt, "home/tab/workspaces"));
    assert!(!has_key(&rt, "workspace/0"));
    assert!(has_key(&rt, "home/tab/hooks"));
}

#[test]
fn a_home_that_is_not_set_up_has_no_workspaces_tab() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let data = data::load(
        &home,
        &AgentDirs::default(),
        datetime!(2026-12-10 12:00 UTC),
    )
    .unwrap();
    assert!(!data.overview().unwrap().set_up);
    assert_eq!(Tab::shown(data.overview().unwrap()).len(), 4);
}

#[test]
fn settings_lists_each_workspace_and_says_how_to_remove_one() {
    let w = two_workspaces();
    let rt = runtime(&w, Section::Settings, None);
    assert!(has_key(&rt, "settings/workspace/0") && has_key(&rt, "settings/workspace/1"));
    assert!(says(&rt, "delete its entry from config.toml by hand"));

    let none = world(|_, _| "transcript_roots = []\n".to_owned());
    let rt = runtime(&none, Section::Settings, None);
    assert!(has_key(&rt, "settings/workspaces/none"));
    assert!(says(&rt, "work without one"));
}

#[test]
fn memory_names_the_reach_of_the_selected_rule() {
    let w = two_workspaces();
    save_rules(&w.home);
    let mut rt = runtime(&w, Section::Memory, None);
    rt.state.memory.selected = Some("01J00000000000000000000R02".to_owned());
    rt.invalidate();
    rt.frame(1.0);
    assert!(says(&rt, "Sessions in github.com/acme/api"));
    rt.state.memory.selected = Some("01J00000000000000000000R03".to_owned());
    rt.invalidate();
    rt.frame(1.0);
    assert!(says(&rt, "Sessions served by beta"));
    rt.state.memory.selected = Some("01J00000000000000000000R01".to_owned());
    rt.invalidate();
    rt.frame(1.0);
    assert!(!has_key(&rt, "memory/reach"));
}

#[test]
fn the_app_writes_nothing_to_the_config_when_it_reads_the_workspaces() {
    let w = two_workspaces();
    let before = std::fs::read(w.home.join("config.toml")).unwrap();
    let files = |p: &Path| std::fs::read_dir(p).unwrap().count();
    let (home_files, acme_files) = (files(&w.home), files(&w.acme.join(".cyber")));
    let _ = load(&w);
    assert_eq!(std::fs::read(w.home.join("config.toml")).unwrap(), before);
    assert_eq!(files(&w.home), home_files);
    assert_eq!(files(&w.acme.join(".cyber")), acme_files);
}
