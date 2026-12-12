#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use cyber_core::loadouts::install::receipt_hash;
use cyber_core::packs::origin::{Origin, OriginSource, ReviewRef};
use cyber_core::packs::review::PackReview;
use cyber_core::records::Verdict;
use time::OffsetDateTime;

pub struct Form {
    pub dir: PathBuf,
    pub hash: String,
}

fn at() -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(1_794_000_000).unwrap()
}

pub fn install(home: &Path, name: &str, skills: &[&str]) -> Form {
    let dir = home.join("installed/loadouts").join(name);
    let mut files: BTreeMap<String, String> = BTreeMap::new();
    let mut put = |relative: String, text: String| {
        let path = dir.join(&relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, &text).unwrap();
        files.insert(relative, cyber_core::hash(text.as_bytes()));
    };
    put(
        "loadout.toml".to_owned(),
        "protocol = \"CYBER_V1\"\ninstincts = [\"core\"]\n".to_owned(),
    );
    let quoted: Vec<String> = skills.iter().map(|s| format!("\"{s}\"")).collect();
    put(
        "instincts/core/instinct.toml".to_owned(),
        format!(
            "protocol = \"CYBER_V1\"\nskills = [{}]\n",
            quoted.join(", ")
        ),
    );
    put(
        "plugin/.claude-plugin/plugin.json".to_owned(),
        format!(
            "{{\"name\":\"loadout-{name}\",\"description\":\"Cyber's first-party loadout {name}\"}}\n"
        ),
    );
    for skill in skills {
        put(
            format!("plugin/skills/{skill}/SKILL.md"),
            format!("---\nname: \"{skill}\"\ndescription: \"About {skill}\"\nlicense: \"MIT\"\n---\nBody of {skill}.\n"),
        );
    }
    let hash = receipt_hash(&files);
    let record = PackReview {
        id: "01JCA5ZB3K9V7Q2M4N6P8R0T1W".into(),
        pack: name.into(),
        version: "1.2.1".into(),
        source: format!("cyber:loadouts/{name}"),
        commit: None,
        repo_id: None,
        pack_hash: hash.clone(),
        reviewer: "loadout-reviewer".into(),
        persona_hash: "a".repeat(64),
        invocation: "claude -p".into(),
        warnings: vec![],
        verdict: Verdict::Confirm,
        notes: "Fine.".into(),
        findings: vec![],
        at: at(),
    };
    Origin {
        name: name.into(),
        version: "1.2.1".into(),
        source: OriginSource::Builtin {
            release: "1.2.1".into(),
        },
        commit: None,
        pack_hash: hash.clone(),
        files,
        review: ReviewRef {
            id: record.id.clone(),
            verdict: Verdict::Confirm,
            at: at(),
            record,
        },
        registry_review: None,
        added: at(),
        updated: at(),
    }
    .save(&dir)
    .unwrap();
    Form { dir, hash }
}

pub fn guard(profile: &Path) {
    let settings = profile.join("settings.json");
    fs::create_dir_all(profile).unwrap();
    let mut tree: serde_json::Value = fs::read_to_string(&settings)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    tree["hooks"] = serde_json::json!({"PreToolUse": [{
        "matcher": "Bash",
        "hooks": [{"type": "command", "command": "cyber guard check --agent claude-code"}]
    }]});
    fs::write(settings, tree.to_string()).unwrap();
}

pub fn index_text(withdrawn: &[(&str, &str, &str)]) -> String {
    let mut text = String::from("personas = []\n");
    for (hash, version, reason) in withdrawn {
        text.push_str(&format!(
            "[[withdrawn]]\nhash = \"{hash}\"\nversion = \"{version}\"\nreason = \"{reason}\"\n"
        ));
    }
    text
}
