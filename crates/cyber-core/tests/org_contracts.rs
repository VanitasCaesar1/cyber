//! The Rust half of the org brain's contract test
//! (docs/designs/org-contracts.md, "Proving both sides agree"). The hub's
//! half validates the same fixtures against the schemas.
//!
//! - Every schema under `record/`, `wire/` and `local/` has a type in the
//!   table below, a `minimal.json`, a `full.json` and an invalid fixture.
//! - Every valid fixture parses and writes back equal as JSON.
//! - Every invalid fixture fails to parse.
//! - Every object in every valid fixture, given a field its schema doesn't
//!   name, fails to parse.
//! - Every `enum` and `const` value in the schemas, and every form of
//!   `via`, appears in some valid fixture, so a value dropped or renamed on
//!   one side fails the other side's test.
//! - Every `refused-by-code` fixture fails too: these are valid to the
//!   schemas, and each breaks a rule only code can check (an impossible
//!   date, `seq` order, a record from another stream). The hub's test
//!   requires the schema to accept them and its own checks to refuse them.
//! - The vectors run through `repo::normalise`, the `repo` newtype and the
//!   path newtype.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use cyber_core::org::{self, common, local, record, repo, wire, ContractError, Shape};
use serde_json::Value;

type RoundTrip = fn(&str) -> Result<Value, ContractError>;

fn round_trip<T: Shape>(text: &str) -> Result<Value, ContractError> {
    let value: T = org::parse(text)?;
    Ok(serde_json::to_value(&value)?)
}

/// Each schema, by its path under `schemas/` without `.json`, and its type.
const TABLE: &[(&str, RoundTrip)] = &[
    ("record/note", round_trip::<record::Note>),
    ("record/file", round_trip::<record::File>),
    ("record/proposal", round_trip::<record::Proposal>),
    ("record/rule", round_trip::<record::Rule>),
    ("record/inbox-message", round_trip::<record::InboxMessage>),
    ("wire/hello", round_trip::<wire::Hello>),
    ("wire/changes-request", round_trip::<wire::ChangesRequest>),
    ("wire/changes", round_trip::<wire::Changes>),
    ("wire/notice", round_trip::<wire::Notice>),
    ("wire/put", round_trip::<wire::Put>),
    ("wire/put-ticket", round_trip::<wire::PutTicket>),
    ("wire/commit", round_trip::<wire::Commit>),
    ("wire/delete", round_trip::<wire::Delete>),
    ("wire/link-request", round_trip::<wire::LinkRequest>),
    ("wire/link", round_trip::<wire::Link>),
    ("wire/result", round_trip::<wire::WriteResult>),
    ("wire/error", round_trip::<wire::ApiError>),
    ("wire/pending", round_trip::<wire::Pending>),
    ("local/directory", round_trip::<local::Directory>),
    ("local/manifest", round_trip::<local::Manifest>),
    ("local/export", round_trip::<local::Export>),
];

fn contracts() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../contracts/org")
}

fn json_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    files
}

/// Every schema path under `record/`, `wire/` and `local/`, without `.json`.
fn schema_names() -> BTreeSet<String> {
    let schemas = contracts().join("schemas");
    let mut names = BTreeSet::new();
    for group in ["record", "wire", "local"] {
        for file in json_files(&schemas.join(group)) {
            let stem = file.file_stem().unwrap().to_string_lossy();
            names.insert(format!("{group}/{stem}"));
        }
    }
    names
}

#[test]
fn every_schema_has_a_type_and_every_type_a_schema() {
    let schemas = schema_names();
    let table: BTreeSet<String> = TABLE.iter().map(|(n, _)| n.to_string()).collect();
    assert_eq!(schemas, table, "schemas and the table of types differ");
}

#[test]
fn every_schema_has_minimal_full_and_invalid_fixtures() {
    let fixtures = contracts().join("fixtures");
    for (name, _) in TABLE {
        let valid = fixtures.join("valid").join(name);
        for want in ["minimal.json", "full.json"] {
            assert!(valid.join(want).is_file(), "{name}: no {want}");
        }
        assert!(
            !json_files(&fixtures.join("invalid").join(name)).is_empty(),
            "{name}: no invalid fixture"
        );
    }
}

#[test]
fn valid_fixtures_parse_and_write_back_unchanged() {
    let fixtures = contracts().join("fixtures/valid");
    let mut checked = 0;
    for (name, round_trip) in TABLE {
        for file in json_files(&fixtures.join(name)) {
            let text = fs::read_to_string(&file).unwrap();
            let want: Value = serde_json::from_str(&text).unwrap();
            let got =
                round_trip(&text).unwrap_or_else(|e| panic!("{}: refused: {e}", file.display()));
            assert_eq!(got, want, "{}: written back differently", file.display());
            checked += 1;
        }
    }
    assert!(checked >= 2 * TABLE.len());
}

#[test]
fn invalid_fixtures_are_refused() {
    let fixtures = contracts().join("fixtures/invalid");
    let mut checked = 0;
    for (name, round_trip) in TABLE {
        for file in json_files(&fixtures.join(name)) {
            let text = fs::read_to_string(&file).unwrap();
            assert!(
                round_trip(&text).is_err(),
                "{}: accepted, but it is an invalid fixture",
                file.display()
            );
            checked += 1;
        }
    }
    assert!(checked >= TABLE.len());
}

#[test]
fn fixtures_refused_by_code_are_refused() {
    let fixtures = contracts().join("fixtures/refused-by-code");
    let mut checked = 0;
    for (name, round_trip) in TABLE {
        for file in json_files(&fixtures.join(name)) {
            let text = fs::read_to_string(&file).unwrap();
            assert!(
                round_trip(&text).is_err(),
                "{}: accepted, but its rule is broken",
                file.display()
            );
            checked += 1;
        }
    }
    assert!(checked > 0);
}

#[test]
fn no_fixture_folder_is_missing_from_the_table() {
    let table: BTreeSet<&str> = TABLE.iter().map(|(n, _)| *n).collect();
    for side in ["valid", "invalid", "refused-by-code"] {
        let root = contracts().join("fixtures").join(side);
        for group in fs::read_dir(&root).unwrap().filter_map(|e| e.ok()) {
            for dir in fs::read_dir(group.path()).unwrap().filter_map(|e| e.ok()) {
                let name = format!(
                    "{}/{}",
                    group.file_name().to_string_lossy(),
                    dir.file_name().to_string_lossy()
                );
                assert!(
                    table.contains(name.as_str()),
                    "{side}/{name}: no such schema"
                );
            }
        }
    }
}

#[test]
fn repository_addresses_normalise_as_the_vectors_say() {
    let text = fs::read_to_string(contracts().join("fixtures/vectors/repo-url.json")).unwrap();
    let vectors: Value = serde_json::from_str(&text).unwrap();
    for case in vectors["cases"].as_array().unwrap() {
        let input = case["input"].as_str().unwrap();
        let output = case["output"].as_str().unwrap();
        match repo::normalise(input) {
            Ok(repo) => assert_eq!(repo.as_str(), output, "{input:?}"),
            Err(e) => panic!("{input:?} refused: {e}"),
        }
    }
    for input in vectors["refused"].as_array().unwrap() {
        let input = input.as_str().unwrap();
        assert!(repo::normalise(input).is_err(), "{input:?} accepted");
    }
}

#[test]
fn repository_values_follow_the_vectors() {
    let text = fs::read_to_string(contracts().join("fixtures/vectors/repo.json")).unwrap();
    let vectors: Value = serde_json::from_str(&text).unwrap();
    for repo in vectors["valid"].as_array().unwrap() {
        let repo = repo.as_str().unwrap().to_string();
        assert!(
            common::Repo::try_from(repo.clone()).is_ok(),
            "{repo:?} refused"
        );
    }
    for repo in vectors["refused"].as_array().unwrap() {
        let repo = repo.as_str().unwrap().to_string();
        assert!(
            common::Repo::try_from(repo.clone()).is_err(),
            "{repo:?} accepted"
        );
    }
}

#[test]
fn paths_follow_the_vectors() {
    let text = fs::read_to_string(contracts().join("fixtures/vectors/path.json")).unwrap();
    let vectors: Value = serde_json::from_str(&text).unwrap();
    for path in vectors["valid"].as_array().unwrap() {
        let path = path.as_str().unwrap().to_string();
        assert!(
            common::OrgPath::try_from(path.clone()).is_ok(),
            "{path:?} refused"
        );
    }
    for path in vectors["refused"].as_array().unwrap() {
        let path = path.as_str().unwrap().to_string();
        assert!(
            common::OrgPath::try_from(path.clone()).is_err(),
            "{path:?} accepted"
        );
    }
}

#[test]
fn the_api_version_matches_api_json() {
    let text = fs::read_to_string(contracts().join("api.json")).unwrap();
    let api: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(api, serde_json::json!({ "api": org::API }));
}

#[test]
fn a_time_written_from_rust_has_three_fractional_digits() {
    let at = time::macros::datetime!(2026-11-27 13:04:05.123_456 UTC);
    let time = common::Time::try_from(at).unwrap();
    let value = serde_json::to_value(time).unwrap();
    assert_eq!(value, "2026-11-27T13:04:05.123Z");
    // It equals what it reads back as, nanoseconds and all.
    let back: common::Time = serde_json::from_value(value).unwrap();
    assert_eq!(back, time);
    // A year that can't be written is refused, not written wrongly.
    let negative = time::macros::datetime!(-0001-01-01 0:00 UTC);
    assert!(common::Time::try_from(negative).is_err());
    let tomorrow_utc = time::macros::datetime!(9999-12-31 23:00 -05:00);
    assert!(common::Time::try_from(tomorrow_utc).is_err());
}

/// JSON pointers to every object in `value`, except `headers` maps, whose
/// keys are free.
fn object_pointers(value: &Value, at: String, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            if !at.ends_with("/headers") {
                out.push(at.clone());
            }
            for (key, item) in map {
                object_pointers(item, format!("{at}/{key}"), out);
            }
        }
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                object_pointers(item, format!("{at}/{i}"), out);
            }
        }
        _ => {}
    }
}

#[test]
fn an_unknown_field_is_refused_in_every_object() {
    let fixtures = contracts().join("fixtures/valid");
    let mut checked = 0;
    for (name, round_trip) in TABLE {
        for file in json_files(&fixtures.join(name)) {
            let value: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
            let mut pointers = Vec::new();
            object_pointers(&value, String::new(), &mut pointers);
            for pointer in pointers {
                let mut changed = value.clone();
                changed
                    .pointer_mut(&pointer)
                    .and_then(Value::as_object_mut)
                    .unwrap()
                    .insert("unknown_field".to_string(), Value::Bool(true));
                assert!(
                    round_trip(&changed.to_string()).is_err(),
                    "{}: accepted an unknown field at {pointer:?}",
                    file.display()
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 100);
}

fn add_scalar(v: &Value, scope: &str, path: &str, out: &mut BTreeSet<(String, String, String)>) {
    if !v.is_object() && !v.is_array() {
        out.insert((scope.to_string(), path.to_string(), v.to_string()));
    }
}

/// Each `enum` or `const` value in a schema, as JSON text, with where it
/// sits: the schema (`record/rule`, or `common` for a `$defs` entry in
/// `common.json`, or `envelope`) and the property path inside it, so
/// `declined` as a rule's state isn't satisfied by a proposal's. A value
/// under `not` is one the schema forbids, so it is skipped.
fn schema_values(
    schema: &Value,
    scope: &str,
    path: &str,
    out: &mut BTreeSet<(String, String, String)>,
) {
    let Some(map) = schema.as_object() else {
        if let Some(items) = schema.as_array() {
            for item in items {
                schema_values(item, scope, path, out);
            }
        }
        return;
    };
    for (key, item) in map {
        match key.as_str() {
            "enum" => {
                for v in item.as_array().into_iter().flatten() {
                    add_scalar(v, scope, path, out);
                }
            }
            "const" => add_scalar(item, scope, path, out),
            "not" => {}
            "properties" => {
                for (name, sub) in item.as_object().into_iter().flatten() {
                    let at = if path.is_empty() {
                        name.clone()
                    } else {
                        format!("{path}/{name}")
                    };
                    schema_values(sub, scope, &at, out);
                }
            }
            // `common.json`'s entries are matched by name. Another schema's
            // own entry (`wire/result`'s `tagged_open`) is used from its
            // root, so its values sit at the root's paths.
            "$defs" => {
                for (name, sub) in item.as_object().into_iter().flatten() {
                    let at = if scope == "common" { name } else { path };
                    schema_values(sub, scope, at, out);
                }
            }
            _ => schema_values(item, scope, path, out),
        }
    }
}

/// Every scalar in a fixture, as JSON text, with its schema and property
/// path (array indices left out). A `{kind, record}` pair's record is
/// counted under `record/<kind>`.
fn fixture_values(
    value: &Value,
    scope: &str,
    path: &str,
    out: &mut BTreeSet<(String, String, String)>,
) {
    match value {
        Value::Object(map) => {
            let record_kind = map
                .get("kind")
                .and_then(Value::as_str)
                .filter(|_| map.get("record").is_some_and(Value::is_object));
            for (key, item) in map {
                if key == "record" {
                    if let Some(kind) = record_kind {
                        fixture_values(
                            item,
                            &format!("record/{}", kind.replace('_', "-")),
                            "",
                            out,
                        );
                        continue;
                    }
                }
                let at = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}/{key}")
                };
                fixture_values(item, scope, &at, out);
            }
        }
        Value::Array(items) => {
            for item in items {
                fixture_values(item, scope, path, out);
            }
        }
        _ => {
            out.insert((scope.to_string(), path.to_string(), value.to_string()));
        }
    }
}

#[test]
fn every_enum_value_and_via_form_has_a_valid_fixture() {
    let schemas = contracts().join("schemas");
    let mut wanted = BTreeSet::new();
    for file in json_files(&schemas) {
        let scope = file.file_stem().unwrap().to_string_lossy().to_string();
        let schema: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        schema_values(&schema, &scope, "", &mut wanted);
    }
    for (name, _) in TABLE {
        let file = schemas.join(format!("{name}.json"));
        let schema: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        schema_values(&schema, name, "", &mut wanted);
    }
    let mut seen = BTreeSet::new();
    for (name, _) in TABLE {
        for file in json_files(&contracts().join("fixtures/valid").join(name)) {
            let value: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
            fixture_values(&value, name, "", &mut seen);
        }
    }
    let covered = |(scope, path, v): &(String, String, String)| match scope.as_str() {
        // A `$defs` entry: wherever a field of that name holds it.
        "common" => seen
            .iter()
            .any(|(_, p, x)| x == v && p.rsplit('/').next() == Some(path.as_str())),
        // The envelope: in a record of any kind.
        "envelope" => seen
            .iter()
            .any(|(s, p, x)| s.starts_with("record/") && p == path && x == v),
        _ => seen.contains(&(scope.clone(), path.clone(), v.clone())),
    };
    let mut missing: Vec<String> = wanted
        .iter()
        .filter(|w| !covered(w))
        .map(|(scope, path, v)| format!("{scope} {path}: {v}"))
        .collect();
    let via: BTreeSet<&String> = seen
        .iter()
        .filter(|(_, p, _)| p.rsplit('/').next() == Some("via"))
        .map(|(_, _, v)| v)
        .collect();
    for form in ["cli", "app", "hub-page", "hub"] {
        if !via.contains(&format!("\"{form}\"")) {
            missing.push(format!("via: {form}"));
        }
    }
    if !via.iter().any(|v| v.starts_with("\"mcp:")) {
        missing.push("via: mcp:…".to_string());
    }
    assert!(
        missing.is_empty(),
        "no valid fixture uses:\n{}",
        missing.join("\n")
    );
}
