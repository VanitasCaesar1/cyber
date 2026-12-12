mod frontmatter;
mod index;
pub(crate) mod text;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use time::{OffsetDateTime, UtcOffset};

use super::{parse_instinct, parse_loadout, valid_name, NONE};
use crate::packs::escape;
use crate::packs::files::{
    case_collisions, check_path, check_text, tree_hash, PackFiles, MAX_FILES, MAX_FILE_BYTES,
    MAX_PACK_BYTES,
};
use crate::packs::review::{PackReview, LOADOUT_REVIEWER_NAME};
use crate::records::{decode, Verdict};

pub use frontmatter::DESCRIPTION_MAX;
pub use index::AGENT_CLAUDE_CODE;
pub use index::{parse as parse_index, rewrite as rewrite_index, Index, Listing, Withdrawn};

include!(concat!(env!("OUT_DIR"), "/first_party.rs"));

pub const MAX_ALL_BYTES: usize = 2 * 1024 * 1024;

pub const INDEX_PATH: &str = "index.toml";

const REVIEWS_DIR: &str = "reviews";

const LICENSE_FILES: [&str; 3] = ["LICENSE", "LICENSE.md", "LICENSE.txt"];

const KNOWN_KEYS: [&str; 3] = ["name", "description", "license"];

pub type Files<'a> = &'a [(&'a str, &'a [u8])];

pub fn embedded() -> Files<'static> {
    FIRST_PARTY
}

#[derive(Debug, Clone, Copy)]
pub struct Rules<'a> {
    pub licenses: &'a [String],
    pub repository_license: &'a str,
}

impl<'a> Rules<'a> {
    pub fn new(licenses: &'a [String]) -> Rules<'a> {
        Rules {
            licenses,
            repository_license: env!("CARGO_PKG_LICENSE"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledSkill {
    pub name: String,
    pub instinct: String,
    pub description: String,
    pub license: String,
    pub dropped: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub name: String,
    pub files: PackFiles,
    pub hash: String,
    pub skills: Vec<InstalledSkill>,
    pub bytes: usize,
}

pub fn content_hash(files: &PackFiles) -> String {
    tree_hash(files.iter())
}

pub fn plugin_json(name: &str) -> String {
    format!(
        "{{\"name\":\"loadout-{name}\",\"description\":\"Cyber's first-party loadout {name}\"}}\n"
    )
}

pub fn render_skill(
    name: &str,
    description: &str,
    license: &str,
    loadout: &str,
    body: &str,
) -> String {
    frontmatter::render(name, description, license, loadout, body)
}

pub fn tree_of<P: AsRef<str>, B: AsRef<[u8]>>(files: &[(P, B)], name: &str) -> PackFiles {
    let prefix = format!("{name}/");
    let mut tree = PackFiles::default();
    for (path, bytes) in files {
        if let Some(rest) = path.as_ref().strip_prefix(&prefix) {
            tree.insert(rest.to_owned(), bytes.as_ref().to_vec());
        }
    }
    tree
}

fn limit_errors(tree: &PackFiles) -> Vec<String> {
    let mut errors = Vec::new();
    for (path, bytes) in tree.iter() {
        if bytes.len() as u64 > MAX_FILE_BYTES {
            errors.push(format!(
                "{path}: {} bytes, over the {MAX_FILE_BYTES}-byte limit",
                bytes.len()
            ));
        }
    }
    if tree.total_bytes() > MAX_PACK_BYTES {
        errors.push(format!(
            "{} bytes, over the {MAX_PACK_BYTES}-byte limit",
            tree.total_bytes()
        ));
    }
    if tree.len() > MAX_FILES {
        errors.push(format!(
            "{} files, over the {MAX_FILES}-file limit",
            tree.len()
        ));
    }
    errors
}

enum Place<'a> {
    Loadout,
    Instinct(&'a str),
    Skill { instinct: &'a str, skill: &'a str },
}

fn place(path: &str) -> Option<Place<'_>> {
    let parts: Vec<&str> = path.split('/').collect();
    match parts.as_slice() {
        ["loadout.toml"] => Some(Place::Loadout),
        ["instincts", instinct, "instinct.toml"] => Some(Place::Instinct(instinct)),
        ["instincts", instinct, "skills", skill, _, ..] => Some(Place::Skill { instinct, skill }),
        _ => None,
    }
}

fn utf8<'a>(tree: &'a PackFiles, path: &str) -> Option<&'a str> {
    tree.get(path)
        .and_then(|bytes| std::str::from_utf8(bytes).ok())
}

struct Layout<'a> {
    instincts: BTreeMap<&'a str, BTreeSet<&'a str>>,
}

fn layout<'a>(tree: &'a PackFiles, errors: &mut Vec<String>) -> Layout<'a> {
    let mut instincts: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for path in tree.paths() {
        match place(path) {
            Some(Place::Loadout) => {}
            Some(Place::Instinct(instinct)) => {
                instincts.entry(instinct).or_default();
            }
            Some(Place::Skill { instinct, skill }) => {
                instincts.entry(instinct).or_default().insert(skill);
            }
            None => errors.push(format!("unexpected file {path}")),
        }
    }
    Layout { instincts }
}

fn names_match(what: &str, listed: &[String], found: &BTreeSet<&str>, errors: &mut Vec<String>) {
    let mut seen = BTreeSet::new();
    for name in listed {
        if !seen.insert(name.clone()) {
            errors.push(format!("{what}: {} is named twice", escape(name)));
        }
    }
    for name in listed {
        if !found.contains(name.as_str()) {
            errors.push(format!("{what}: {} has no folder", escape(name)));
        }
    }
    for name in found {
        if !seen.contains(*name) {
            errors.push(format!("{what}: the folder {name} is not named"));
        }
    }
}

struct SkillSource {
    instinct: String,
    name: String,
    description: String,
    license: String,
    dropped: Vec<String>,
    body: String,
}

fn read_skill(
    tree: &PackFiles,
    instinct: &str,
    skill: &str,
    rules: &Rules,
    errors: &mut Vec<String>,
) -> Option<SkillSource> {
    let path = format!("instincts/{instinct}/skills/{skill}/SKILL.md");
    let Some(bytes) = tree.get(&path) else {
        errors.push(format!("{path}: missing"));
        return None;
    };
    let Ok(source) = std::str::from_utf8(bytes) else {
        return None;
    };
    let parsed = match frontmatter::parse(source) {
        Ok(parsed) => parsed,
        Err(why) => {
            errors.push(format!("{path}: {why}"));
            return None;
        }
    };
    let before = errors.len();
    let mut fail = |why: String| errors.push(format!("{path}: {why}"));
    match parsed.get("name") {
        None => fail("name is missing".to_owned()),
        Some(name) if name != skill => {
            fail(format!("name {name} differs from the folder {skill}"));
        }
        Some(name) if !valid_name(name) => fail(format!("name {name} breaks the name rule")),
        Some(_) => {}
    }
    let description = parsed.get("description").unwrap_or_default();
    if description.is_empty() {
        fail("description is missing".to_owned());
    } else if description.chars().count() > DESCRIPTION_MAX {
        fail(format!("description is over {DESCRIPTION_MAX} characters"));
    }
    let license = parsed.get("license").unwrap_or_default();
    if license.is_empty() {
        fail("license is missing".to_owned());
    } else if !rules.licenses.iter().any(|l| l == license) {
        fail(format!("license {license} is not on the registry's list"));
    } else if license != rules.repository_license {
        let folder = format!("instincts/{instinct}/skills/{skill}/");
        if !LICENSE_FILES
            .iter()
            .any(|file| tree.get(&format!("{folder}{file}")).is_some())
        {
            fail(format!(
                "license {license} differs from the repository's, so the skill needs its LICENSE file"
            ));
        }
    }
    if errors.len() > before {
        return None;
    }
    let dropped = parsed
        .fields
        .iter()
        .map(|(key, _)| key.as_str())
        .filter(|key| !KNOWN_KEYS.contains(key))
        .map(str::to_owned)
        .collect();
    Some(SkillSource {
        instinct: instinct.to_owned(),
        name: skill.to_owned(),
        description: description.to_owned(),
        license: license.to_owned(),
        dropped,
        body: parsed.body,
    })
}

pub fn installed_form(
    name: &str,
    tree: &PackFiles,
    rules: &Rules,
) -> Result<Installed, Vec<String>> {
    let mut errors = Vec::new();
    if !valid_name(name) || name == NONE {
        errors.push(format!("{}: not a valid loadout name", escape(name)));
    }
    errors.extend(limit_errors(tree));
    for (path, bytes) in tree.iter() {
        if let Err(why) = check_path(path) {
            errors.push(why);
        }
        if let Err(why) = check_text(path, bytes) {
            errors.push(why);
        } else if text::is_markdown(path) {
            if let Some(source) = utf8(tree, path) {
                errors.extend(text::markdown_errors(path, source));
            }
        }
    }
    errors.extend(case_collisions(tree));

    let shape = layout(tree, &mut errors);

    let loadout = match utf8(tree, "loadout.toml") {
        None => {
            errors.push("loadout.toml: missing or not UTF-8".to_owned());
            None
        }
        Some(source) => match parse_loadout(Path::new("loadout.toml"), name, source) {
            Ok(loadout) => Some(loadout),
            Err(why) => {
                errors.push(why.to_string());
                None
            }
        },
    };
    let folders: BTreeSet<&str> = shape.instincts.keys().copied().collect();
    if let Some(loadout) = &loadout {
        names_match(
            "loadout.toml instincts",
            &loadout.instincts,
            &folders,
            &mut errors,
        );
    }

    let mut sources: Vec<SkillSource> = Vec::new();
    let mut owner: BTreeMap<String, String> = BTreeMap::new();
    for (instinct, skills) in &shape.instincts {
        if !valid_name(instinct) {
            errors.push(format!("instincts/{instinct}: not a valid instinct name"));
        }
        let toml_path = format!("instincts/{instinct}/instinct.toml");
        let declared = match utf8(tree, &toml_path) {
            None => {
                errors.push(format!("{toml_path}: missing or not UTF-8"));
                None
            }
            Some(source) => match parse_instinct(Path::new(&toml_path), instinct, source) {
                Ok(parsed) => Some(parsed),
                Err(why) => {
                    errors.push(why.to_string());
                    None
                }
            },
        };
        if let Some(declared) = declared {
            names_match(
                &format!("{toml_path} skills"),
                &declared.skills,
                skills,
                &mut errors,
            );
        }
        for skill in skills {
            if !valid_name(skill) {
                errors.push(format!(
                    "instincts/{instinct}/skills/{skill}: not a valid skill name"
                ));
            }
            if let Some(first) = owner.insert((*skill).to_owned(), (*instinct).to_owned()) {
                errors.push(format!("skill {skill} is in both {first} and {instinct}"));
            }
            if let Some(read) = read_skill(tree, instinct, skill, rules, &mut errors) {
                sources.push(read);
            }
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }

    let mut files = PackFiles::default();
    for (path, bytes) in tree.iter() {
        match place(path) {
            Some(Place::Loadout | Place::Instinct(_)) => {
                files.insert(path.to_owned(), bytes.to_vec());
            }
            Some(Place::Skill { instinct, skill }) => {
                let rest = &path[format!("instincts/{instinct}/skills/{skill}/").len()..];
                let target = format!("plugin/skills/{skill}/{rest}");
                if rest == "SKILL.md" {
                    let Some(source) = sources.iter().find(|s| s.name == skill) else {
                        continue;
                    };
                    let rendered = frontmatter::render(
                        &source.name,
                        &source.description,
                        &source.license,
                        name,
                        &source.body,
                    );
                    files.insert(target, rendered.into_bytes());
                } else {
                    files.insert(target, bytes.to_vec());
                }
            }
            None => {}
        }
    }
    files.insert(
        "plugin/.claude-plugin/plugin.json".to_owned(),
        plugin_json(name).into_bytes(),
    );
    let bytes = sources
        .iter()
        .map(|s| s.name.len() + s.description.len())
        .sum();
    let mut skills: Vec<InstalledSkill> = sources
        .into_iter()
        .map(|s| InstalledSkill {
            name: s.name,
            instinct: s.instinct,
            description: s.description,
            license: s.license,
            dropped: s.dropped,
        })
        .collect();
    skills.sort_by(|a, b| (&a.instinct, &a.name).cmp(&(&b.instinct, &b.name)));
    Ok(Installed {
        name: name.to_owned(),
        hash: content_hash(&files),
        files,
        skills,
        bytes,
    })
}

#[derive(Debug, Clone, Default)]
pub struct Report {
    pub problems: Vec<String>,
    pub built: BTreeMap<String, Installed>,
    pub index: Option<Index>,
}

pub fn review_date(at: OffsetDateTime) -> String {
    let date = at.to_offset(UtcOffset::UTC).date();
    format!(
        "{:04}-{:02}-{:02}",
        date.year(),
        u8::from(date.month()),
        date.day()
    )
}

fn is_listing_review(review: &PackReview, name: &str, index: &Index) -> bool {
    review.reviewer == LOADOUT_REVIEWER_NAME
        && review.verdict == Verdict::Confirm
        && review.source == format!("cyber:loadouts/{name}")
        && index.personas.contains(&review.persona_hash)
}

pub fn embedded_reviews<P: AsRef<str>, B: AsRef<[u8]>>(files: &[(P, B)]) -> Vec<PackReview> {
    files
        .iter()
        .filter(|(path, _)| {
            let parts: Vec<&str> = path.as_ref().split('/').collect();
            matches!(parts.as_slice(), [REVIEWS_DIR, file] if file.ends_with(".json"))
        })
        .filter_map(|(_, bytes)| decode::<PackReview>(bytes.as_ref()).ok())
        .collect()
}

pub fn listing_review<'a>(
    name: &str,
    hash: &str,
    reviews: &'a [PackReview],
    index: &Index,
) -> Option<&'a PackReview> {
    let same: Vec<&PackReview> = reviews
        .iter()
        .filter(|r| r.pack == name && r.pack_hash == hash)
        .collect();
    if same.iter().any(|r| r.verdict == Verdict::Reject) {
        return None;
    }
    same.into_iter()
        .filter(|r| is_listing_review(r, name, index))
        .max_by_key(|r| r.at)
}

fn review_problems(
    listing: &Listing,
    hash: &str,
    reviews: &[PackReview],
    index: &Index,
    problems: &mut Vec<String>,
) {
    let name = &listing.name;
    let same: Vec<&PackReview> = reviews
        .iter()
        .filter(|r| r.pack == *name && r.pack_hash == hash)
        .collect();
    if let Some(rejected) = same.iter().find(|r| r.verdict == Verdict::Reject) {
        problems.push(format!(
            "{name}: review {} rejected this content; change it or delete the reject in a reviewed pull request",
            rejected.id
        ));
        return;
    }
    if same.is_empty() {
        problems.push(format!("{name}: no review of this content"));
        return;
    }
    let Some(latest) = listing_review(name, hash, reviews, index) else {
        problems.push(format!(
            "{name}: no confirming review of this content by a persona in index.toml"
        ));
        return;
    };
    let date = review_date(latest.at);
    if listing.reviewed != date {
        problems.push(format!(
            "{name}: reviewed is {}, but the review is dated {date}",
            listing.reviewed
        ));
    }
}

pub fn check<P: AsRef<str>, B: AsRef<[u8]>>(files: &[(P, B)], rules: &Rules) -> Report {
    let mut report = Report::default();
    let mut review_files: Vec<(&str, &[u8])> = Vec::new();
    let mut folders: BTreeSet<&str> = BTreeSet::new();
    let mut index_text: Option<&[u8]> = None;
    for (path, bytes) in files {
        let path = path.as_ref();
        let bytes = bytes.as_ref();
        let parts: Vec<&str> = path.split('/').collect();
        match parts.as_slice() {
            [INDEX_PATH] => index_text = Some(bytes),
            [REVIEWS_DIR, file] if file.ends_with(".json") => review_files.push((path, bytes)),
            [folder, _, ..] if *folder != REVIEWS_DIR => {
                folders.insert(folder);
            }
            _ => report
                .problems
                .push(format!("{}: unexpected file", escape(path))),
        }
    }

    let index = match index_text.map(|bytes| {
        std::str::from_utf8(bytes)
            .map_err(|_| "not UTF-8".to_owned())
            .and_then(parse_index)
    }) {
        None => {
            report.problems.push(format!("{INDEX_PATH}: missing"));
            None
        }
        Some(Err(why)) => {
            report.problems.push(format!("{INDEX_PATH}: {why}"));
            None
        }
        Some(Ok(index)) => Some(index),
    };

    let mut reviews: Vec<PackReview> = Vec::new();
    for (path, bytes) in review_files {
        match decode::<PackReview>(bytes) {
            Err(why) => report.problems.push(format!("{}: {why}", escape(path))),
            Ok(review) => {
                let expected = format!("{REVIEWS_DIR}/{}-{}.json", review.pack, review.pack_hash);
                if path != expected {
                    report.problems.push(format!(
                        "{}: a review of {} belongs in {expected}",
                        escape(path),
                        review.pack
                    ));
                }
                reviews.push(review);
            }
        }
    }

    let mut all_bytes = 0usize;
    for folder in &folders {
        let tree = tree_of(files, folder);
        all_bytes += tree.total_bytes();
        match installed_form(folder, &tree, rules) {
            Ok(installed) => {
                report.built.insert((*folder).to_owned(), installed);
            }
            Err(errors) => {
                for why in errors {
                    report.problems.push(format!("{folder}: {}", escape(&why)));
                }
            }
        }
    }
    if all_bytes > MAX_ALL_BYTES {
        report.problems.push(format!(
            "the loadouts hold {all_bytes} bytes together, over the {MAX_ALL_BYTES}-byte limit"
        ));
    }

    if let Some(index) = &index {
        for listing in &index.loadouts {
            let name = &listing.name;
            if !folders.contains(name.as_str()) {
                report
                    .problems
                    .push(format!("{name}: listed in {INDEX_PATH} but has no folder"));
                continue;
            }
            let Some(installed) = report.built.get(name) else {
                continue;
            };
            let mut found = Vec::new();
            if listing.hash != installed.hash {
                found.push(format!(
                    "hash is {}, but the tree's is {}",
                    listing.hash, installed.hash
                ));
            }
            if listing.skills != installed.skills.len() {
                found.push(format!(
                    "skills is {}, but the tree has {}",
                    listing.skills,
                    installed.skills.len()
                ));
            }
            if listing.bytes != installed.bytes {
                found.push(format!(
                    "bytes is {}, but the tree's names and descriptions hold {}",
                    listing.bytes, installed.bytes
                ));
            }
            let hash = installed.hash.clone();
            for why in found {
                report.problems.push(format!("{name}: {INDEX_PATH}: {why}"));
            }
            review_problems(listing, &hash, &reviews, index, &mut report.problems);
        }
        for folder in &folders {
            if index.listing(folder).is_none() {
                report.problems.push(format!(
                    "{folder}: has a folder but is not listed in {INDEX_PATH}"
                ));
            }
        }
    }
    report.index = index;
    report
}

#[cfg(test)]
mod tests;
