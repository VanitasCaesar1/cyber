use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use cyber_core::packs::files::{pack_hash, read_dir};
use cyber_core::packs::registry::Settings;
use cyber_core::packs::review::{loadout_persona_hash, persona_hash, PackReview};
use cyber_core::records::Verdict;
use time::OffsetDateTime;

const PACK: &str = "gotchas";

fn source_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for item in fs::read_dir(from).unwrap() {
        let item = item.unwrap();
        let target = to.join(item.file_name());
        if item.file_type().unwrap().is_dir() {
            copy_dir(&item.path(), &target);
        } else {
            fs::copy(item.path(), target).unwrap();
        }
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(dir)
        .args([
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.com",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn settings_text() -> String {
    format!(
        "protocol = \"CYBER_V1\"\nrepo = \"https://github.com/VanitasCaesar1/cyber\"\n\
         first_party = [\"VanitasCaesar1\"]\nlicenses = [\"MIT\"]\n\
         personas = [\"{}\"]\nconfusable_ok = []\n",
        persona_hash()
    )
}

fn entry_text(name: &str, pack: &str, commit: &str) -> String {
    format!(
        "protocol = \"CYBER_V1\"\nname = \"{name}\"\n\
         repo = \"https://github.com/VanitasCaesar1/cyber\"\nrepo_id = 1\nowner_id = 2\n\
         path = \"packs/{pack}\"\ncommit = \"{commit}\"\nmaintainers = [\"VanitasCaesar1\"]\n"
    )
}

struct Repo {
    dir: tempfile::TempDir,
    commit: String,
}

impl Repo {
    fn new() -> Repo {
        Repo::with_packs(&[])
    }

    fn with_packs(more: &[&str]) -> Repo {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        git(root, &["init", "--quiet", "-b", "main"]);
        fs::create_dir_all(root.join("registry/packs")).unwrap();
        fs::create_dir_all(root.join("registry/reviews")).unwrap();
        fs::write(root.join("registry/registry.toml"), settings_text()).unwrap();
        fs::write(root.join("registry/packs/.gitkeep"), "").unwrap();
        fs::write(root.join("registry/reviews/.gitkeep"), "").unwrap();
        fs::create_dir_all(root.join("registry/site")).unwrap();
        for css in ["registry.css", "theme.css"] {
            fs::copy(
                source_root().join("registry/site").join(css),
                root.join("registry/site").join(css),
            )
            .unwrap();
        }
        for pack in std::iter::once(&PACK).chain(more) {
            copy_dir(
                &source_root().join("packs").join(pack),
                &root.join("packs").join(pack),
            );
        }
        let repo = Repo {
            commit: String::new(),
            dir,
        };
        repo.commit_all("packs");
        let commit = git(repo.root(), &["rev-parse", "HEAD"]);
        Repo { commit, ..repo }
    }

    fn root(&self) -> &Path {
        self.dir.path()
    }

    fn commit_all(&self, message: &str) {
        git(self.root(), &["add", "-A"]);
        git(self.root(), &["commit", "--quiet", "-m", message]);
        git(
            self.root(),
            &["update-ref", "refs/remotes/origin/main", "HEAD"],
        );
    }

    fn edit_pack(&mut self, pack: &str, file: &str, from: &str, to: &str) {
        let path = self.root().join("packs").join(pack).join(file);
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains(from), "{from}");
        fs::write(&path, text.replace(from, to)).unwrap();
        self.commit_all("edit");
        self.commit = git(self.root(), &["rev-parse", "HEAD"]);
    }

    fn add_entry(&self, name: &str, pack: &str) {
        fs::write(
            self.root().join(format!("registry/packs/{name}.toml")),
            entry_text(name, pack, &self.commit),
        )
        .unwrap();
    }

    fn add_review(&self, id: &str, name: &str, verdict: Verdict) {
        let (files, _) = read_dir(&self.root().join("packs").join(name)).unwrap();
        let review = PackReview {
            id: id.to_owned(),
            pack: name.to_owned(),
            version: "1.0.0".to_owned(),
            source: "s".to_owned(),
            commit: Some(self.commit.clone()),
            repo_id: Some(1),
            pack_hash: pack_hash(&files),
            reviewer: "pack-reviewer".to_owned(),
            persona_hash: persona_hash(),
            invocation: "test".to_owned(),
            warnings: vec![],
            verdict,
            notes: "n".to_owned(),
            findings: vec![],
            at: OffsetDateTime::from_unix_timestamp(1_794_000_000).unwrap(),
        };
        review
            .save_new(&self.root().join(format!("registry/reviews/{id}.json")))
            .unwrap();
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_cyber-registry"))
            .args(args)
            .arg("--repo-root")
            .arg(self.root())
            .output()
            .unwrap()
    }
}

fn text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn build_writes_the_index_of_a_listed_pack() {
    let repo = Repo::new();
    repo.add_entry(PACK, PACK);
    repo.add_review("01JCA5ZB3K9V7Q2M4N6P8R0T1W", PACK, Verdict::Confirm);
    repo.commit_all("entry");

    let out = repo.root().join("out");
    let output = repo.run(&["build", "--offline", "--out", out.to_str().unwrap()]);
    assert!(output.status.success(), "{output:?}");
    assert!(text(&output).contains("1 listed: 1 first-party, 0 by other owners"));
    assert!(!text(&output).contains("unlisted"));

    let index: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("index.json")).unwrap()).unwrap();
    assert_eq!(index["protocol"], "CYBER_V1");
    assert_eq!(index["generated"], "2026-11-06T21:20:00Z");
    assert_eq!(
        index["counts"],
        serde_json::json!({"listed": 1, "first_party": 1, "other_owners": 0})
    );
    let pack = &index["packs"][0];
    assert_eq!(pack["name"], PACK);
    assert_eq!(pack["owner"], "VanitasCaesar1");
    assert_eq!(pack["first_party"], true);
    assert_eq!(pack["kind"], "passes");
    assert_eq!(pack["commit"], repo.commit.as_str());
    assert_eq!(pack["review"]["id"], "01JCA5ZB3K9V7Q2M4N6P8R0T1W");
    assert_eq!(pack["review"]["verdict"], "confirm");
    assert_eq!(pack["passes"][0]["name"], PACK);
    let on_disk: Vec<String> = {
        let (files, _) = read_dir(&repo.root().join("packs").join(PACK)).unwrap();
        files.paths().map(str::to_owned).collect()
    };
    let listed: Vec<String> = pack["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["path"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(listed, on_disk);
    assert_eq!(pack["files"][0]["sha256"].as_str().unwrap().len(), 64);

    let again = repo.root().join("again");
    let output = repo.run(&["build", "--offline", "--out", again.to_str().unwrap()]);
    assert!(output.status.success());
    assert_eq!(
        fs::read(out.join("index.json")).unwrap(),
        fs::read(again.join("index.json")).unwrap()
    );

    let check = repo.run(&["check", "--offline"]);
    assert!(check.status.success(), "{check:?}");
    assert!(text(&check).contains(&format!("ok {PACK}")));
    assert!(text(&check).ends_with("1 listed: 1 first-party, 0 by other owners\n"));
}

#[test]
fn an_entry_without_a_review_is_unlisted_and_fails_check() {
    let repo = Repo::new();
    repo.add_entry(PACK, PACK);
    repo.commit_all("entry");

    let out = repo.root().join("out");
    let output = repo.run(&["build", "--offline", "--out", out.to_str().unwrap()]);
    assert!(output.status.success(), "{output:?}");
    assert!(
        text(&output).contains(&format!("unlisted {PACK}: ")),
        "{}",
        text(&output)
    );
    let index: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("index.json")).unwrap()).unwrap();
    assert_eq!(index["counts"]["listed"], 0);
    assert!(index["packs"].as_array().unwrap().is_empty());

    let check = repo.run(&["check", "--offline"]);
    assert_eq!(check.status.code(), Some(1), "{check:?}");
    assert!(text(&check).contains(&format!("error {PACK}: ")));
    assert!(text(&check).contains("0 listed: 0 first-party, 0 by other owners"));
}

#[test]
fn a_confusable_name_fails_check() {
    let repo = Repo::new();
    repo.add_entry(PACK, PACK);
    repo.add_review("01JCA5ZB3K9V7Q2M4N6P8R0T1W", PACK, Verdict::Confirm);
    repo.add_entry("g0tchas", PACK);
    repo.commit_all("entries");

    let check = repo.run(&["check", "--offline"]);
    assert_eq!(check.status.code(), Some(1), "{check:?}");
    let stdout = text(&check);
    assert!(
        stdout.contains("error gotchas: the name is confusable with g0tchas"),
        "{stdout}"
    );
    assert!(
        stdout.contains("error g0tchas: the name is confusable with gotchas"),
        "{stdout}"
    );
}

#[test]
fn an_empty_registry_passes() {
    let repo = Repo::new();
    let check = repo.run(&["check", "--offline"]);
    assert!(check.status.success(), "{check:?}");
    assert_eq!(text(&check), "0 listed: 0 first-party, 0 by other owners\n");
}

fn stub_command(verdict: &str) -> String {
    let script = source_root().join("fixtures/stub-model/model.sh");
    serde_json::json!([
        "env",
        "CYBER_STUB_REVIEW=1",
        format!("CYBER_STUB_VERDICT={verdict}"),
        script.to_string_lossy()
    ])
    .to_string()
}

fn reviews(repo: &Repo) -> Vec<PackReview> {
    let mut found = Vec::new();
    for item in fs::read_dir(repo.root().join("registry/reviews")).unwrap() {
        let path = item.unwrap().path();
        if path.extension().is_some_and(|e| e == "json") {
            found.push(PackReview::load(&path).unwrap());
        }
    }
    found
}

#[test]
fn review_saves_a_confirming_review_and_exits_0() {
    let repo = Repo::new();
    repo.add_entry(PACK, PACK);
    repo.commit_all("entry");
    let entry = repo.root().join(format!("registry/packs/{PACK}.toml"));
    let output = repo.run(&[
        "review",
        "--entry",
        entry.to_str().unwrap(),
        "--model-command",
        &stub_command("confirm"),
    ]);
    assert!(output.status.success(), "{output:?}");
    let saved = reviews(&repo);
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].verdict, Verdict::Confirm);
    assert_eq!(saved[0].pack, PACK);
    assert_eq!(saved[0].repo_id, Some(1));
    assert_eq!(saved[0].persona_hash, persona_hash());
    assert!(text(&output).contains(&format!("{}.json", saved[0].id)));

    let check = repo.run(&["check", "--offline"]);
    assert!(check.status.success(), "{check:?}");
}

#[test]
fn review_by_name_writes_a_reject_and_exits_1() {
    let repo = Repo::new();
    repo.add_entry(PACK, PACK);
    repo.commit_all("entry");
    let output = repo.run(&["review", PACK, "--model-command", &stub_command("reject")]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let saved = reviews(&repo);
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].verdict, Verdict::Reject);
}

struct LoadoutRepo {
    dir: tempfile::TempDir,
}

impl LoadoutRepo {
    fn new() -> LoadoutRepo {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("registry")).unwrap();
        fs::write(
            root.join("registry/registry.toml"),
            settings_text().replace(
                "licenses = [\"MIT\"]",
                "licenses = [\"MIT\", \"Apache-2.0\"]",
            ),
        )
        .unwrap();
        copy_dir(
            &source_root().join("crates/cyber-core/tests/fixtures/loadouts/sample"),
            &root.join("loadouts/sample"),
        );
        LoadoutRepo { dir }
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_cyber-registry"))
            .args(args)
            .arg("--repo-root")
            .arg(self.dir.path())
            .output()
            .unwrap()
    }

    fn folder(&self) -> String {
        self.dir
            .path()
            .join("loadouts/sample")
            .to_string_lossy()
            .into_owned()
    }

    fn reviews(&self) -> Vec<PathBuf> {
        let dir = self.dir.path().join("loadouts/reviews");
        match fs::read_dir(dir) {
            Ok(items) => items.map(|item| item.unwrap().path()).collect(),
            Err(_) => Vec::new(),
        }
    }
}

#[test]
fn review_loadout_writes_the_review_named_by_the_content_and_exits_0() {
    let repo = LoadoutRepo::new();
    let output = repo.run(&[
        "review",
        "--loadout",
        &repo.folder(),
        "--model-command",
        &stub_command("confirm"),
    ]);
    assert!(output.status.success(), "{output:?}");
    let saved = repo.reviews();
    assert_eq!(saved.len(), 1);
    let name = saved[0].file_name().unwrap().to_string_lossy().into_owned();
    let review = PackReview::load(&saved[0]).unwrap();
    assert_eq!(name, format!("sample-{}.json", review.pack_hash));
    assert_eq!(review.pack, "sample");
    assert_eq!(review.reviewer, "loadout-reviewer");
    assert_eq!(review.source, "cyber:loadouts/sample");
    assert_eq!(review.commit, None);
    assert_eq!(review.repo_id, None);
    assert_eq!(review.persona_hash, loadout_persona_hash());
    assert_eq!(review.verdict, Verdict::Confirm);
    assert_eq!(
        review.pack_hash,
        "7fdb93b6cd884612820f998fdb5c659aa679f7a13b0b9980438b3c90d64fbfe3"
    );
    assert!(text(&output).contains(&name));

    let again = repo.run(&[
        "review",
        "--loadout",
        &repo.folder(),
        "--model-command",
        &stub_command("confirm"),
    ]);
    assert!(!again.status.success());
    assert_eq!(repo.reviews().len(), 1);
}

#[test]
fn review_loadout_writes_a_reject_and_exits_1() {
    let repo = LoadoutRepo::new();
    let output = repo.run(&[
        "review",
        "--loadout",
        &repo.folder(),
        "--model-command",
        &stub_command("reject"),
    ]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let saved = repo.reviews();
    assert_eq!(saved.len(), 1);
    assert_eq!(
        PackReview::load(&saved[0]).unwrap().verdict,
        Verdict::Reject
    );
}

#[test]
fn review_loadout_conflicts_with_an_entry_and_a_name() {
    let repo = LoadoutRepo::new();
    let with_entry = repo.run(&["review", "--loadout", &repo.folder(), "--entry", "x.toml"]);
    assert_eq!(with_entry.status.code(), Some(2), "{with_entry:?}");
    let with_name = repo.run(&["review", "gotchas", "--loadout", &repo.folder()]);
    assert_eq!(with_name.status.code(), Some(2), "{with_name:?}");
    assert!(repo.reviews().is_empty());
}

#[test]
fn review_loadout_refuses_a_loadout_with_errors_and_writes_nothing() {
    let repo = LoadoutRepo::new();
    fs::write(
        repo.dir
            .path()
            .join("loadouts/sample/instincts/writing/skills/tone/SKILL.md"),
        "no frontmatter\n",
    )
    .unwrap();
    let output = repo.run(&[
        "review",
        "--loadout",
        &repo.folder(),
        "--model-command",
        &stub_command("confirm"),
    ]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(text(&output).contains("does not start with a --- line"));
    assert!(text(&output).contains("not reviewed"));
    assert!(repo.reviews().is_empty());
}

#[test]
fn review_loadout_refuses_a_dot_file() {
    let repo = LoadoutRepo::new();
    fs::write(repo.dir.path().join("loadouts/sample/.hidden"), "x\n").unwrap();
    let output = repo.run(&[
        "review",
        "--loadout",
        &repo.folder(),
        "--model-command",
        &stub_command("confirm"),
    ]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stderr).contains("dot-files"));
    assert!(repo.reviews().is_empty());
}

#[test]
fn the_repositorys_registry_lists_the_current_persona() {
    let text = fs::read_to_string(source_root().join("registry/registry.toml")).unwrap();
    let settings = Settings::parse(&text).unwrap();
    assert!(settings.personas.contains(&persona_hash()), "{settings:?}");
}

const SCRIPT: &str = "<script>alert(1)</script>";
const GOTCHAS_DESCRIPTION: &str = "Appends surprising behaviour that cost a session time and is not an error to a gotchas or pitfalls note.";

fn html_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn pages(out: &Path) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for dir in [out.to_path_buf(), out.join("packs")] {
        for item in fs::read_dir(&dir).unwrap() {
            let path = item.unwrap().path();
            if path.extension().is_some_and(|e| e == "html") {
                let relative = path
                    .strip_prefix(out)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                found.push((relative, fs::read_to_string(&path).unwrap()));
            }
        }
    }
    found.sort();
    found
}

fn site_repo() -> (Repo, PathBuf) {
    let mut repo = Repo::with_packs(&["paper"]);
    repo.edit_pack(PACK, "pack.toml", GOTCHAS_DESCRIPTION, SCRIPT);
    for name in [PACK, "paper"] {
        repo.add_entry(name, name);
    }
    repo.add_review("01JCA5ZB3K9V7Q2M4N6P8R0T1W", PACK, Verdict::Confirm);
    repo.add_review("01JCA5ZB3K9V7Q2M4N6P8R0T1X", "paper", Verdict::Confirm);
    repo.commit_all("entries");
    let out = repo.root().join("out");
    let landing = source_root().join("docs/site/landing.html");
    let output = repo.run(&[
        "build",
        "--offline",
        "--out",
        out.to_str().unwrap(),
        "--landing",
        landing.to_str().unwrap(),
    ]);
    assert!(output.status.success(), "{output:?}");
    assert!(
        text(&output).contains("2 listed: 2 first-party, 0 by other owners"),
        "{}",
        text(&output)
    );
    assert!(!text(&output).contains("unlisted"), "{}", text(&output));
    (repo, out)
}

#[test]
fn build_writes_the_site_and_a_pack_page_holds_every_file() {
    let (repo, out) = site_repo();
    for file in [
        "index.html",
        "packs.html",
        "themes.html",
        "packs/gotchas.html",
        "packs/paper.html",
        "cyber.css",
        "registry.css",
        "icon.svg",
        "index.json",
    ] {
        assert!(out.join(file).is_file(), "{file}");
    }
    assert_eq!(
        fs::read_to_string(out.join("cyber.css")).unwrap(),
        format!(
            "{}{}",
            cyber_theme::BASE_CSS,
            fs::read_to_string(source_root().join("registry/site/theme.css")).unwrap()
        )
    );
    assert_eq!(
        fs::read_to_string(out.join("registry.css")).unwrap(),
        fs::read_to_string(source_root().join("registry/site/registry.css")).unwrap()
    );

    let index = fs::read_to_string(out.join("packs.html")).unwrap();
    assert!(index.starts_with("<!doctype html>\n<html lang=\"en\">"));
    assert!(index.contains("<body class=\"hp-page hp-page-registry-index\">"));
    assert!(index.contains("<title>Packs | cyber</title>"));
    assert!(
        index.contains("2 packs: 2 first-party, 0 by other owners"),
        "{index}"
    );
    assert!(index.contains("<svg"), "the mark is inlined");
    assert!(index.contains("class=\"hp-mark\""));
    assert!(index.contains("generated 2026-11-06T21:20:00Z"));
    assert!(index.contains("href=\"packs/gotchas.html\""));
    assert!(index.contains("href=\"packs/paper.html\""));
    assert!(index.contains("(github.com/VanitasCaesar1/cyber)"));
    assert!(index.contains("cyber add gotchas --registry ~/Downloads/index.json"));
    assert!(index.contains("<h1>Packs</h1>"));
    assert!(index.contains("href=\"submit.html\""));

    let submit = fs::read_to_string(out.join("submit.html")).unwrap();
    assert!(submit.contains("<body class=\"hp-page hp-page-registry-submit\">"));
    assert!(submit.contains("cyber packs check ./my-pack"));
    assert!(submit.contains("gh api repos/OWNER/REPO --jq"));
    assert!(submit.contains("protocol = &quot;CYBER_V1&quot;"));
    assert!(submit.contains(
        "href=\"https://github.com/VanitasCaesar1/cyber/new/main/registry/packs?filename=my-pack.toml&amp;value="
    ));
    assert!(submit.contains("aria-current=\"page\""));
    assert!(index.contains("fixture test"));
    assert!(index.contains(
        "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src &#39;none&#39;; style-src &#39;self&#39;; img-src &#39;self&#39; data:; font-src &#39;self&#39;\">"
    ));
    assert!(submit
        .contains("href=\"https://github.com/VanitasCaesar1/cyber/blob/main/registry/README.md\""));

    let page = fs::read_to_string(out.join("packs/gotchas.html")).unwrap();
    assert!(page.contains("<body class=\"hp-page hp-page-registry-pack\">"));
    assert!(page.contains("href=\"../packs.html\""));
    assert!(
        page.contains("href=\"../index.html\""),
        "the home link is the landing page"
    );
    assert!(page.contains("href=\"../docs/index.html\""));
    assert!(page.contains(&format!(
        "href=\"https://github.com/VanitasCaesar1/cyber/tree/{}/packs/gotchas\"",
        repo.commit
    )));
    let (files, _) = read_dir(&repo.root().join("packs").join(PACK)).unwrap();
    let mut shown = 0;
    for (path, bytes) in files.iter() {
        let body = String::from_utf8(bytes.to_vec()).unwrap();
        assert!(
            page.contains(&html_escape(&body)),
            "{path} is not in the pack page"
        );
        assert!(page.contains(&format!("<h2>{path} ({} bytes)</h2>", bytes.len())));
        shown += 1;
    }
    assert!(shown > 5);
    let at = |needle: &str| page.find(needle).unwrap_or_else(|| panic!("{needle}"));
    assert!(at("<h2>README.md (") < at("<h2>LICENSE ("));
    assert!(at("<h2>LICENSE (") < at("<h2>pack.toml ("));
    assert!(at("<h2>pack.toml (") < at("<h2>passes/gotchas.toml ("));
    assert!(at("<h2>passes/gotchas.toml (") < at("<h2>tests/"));
    assert!(page.contains("sessions: session records with their task, notes touched and handoff"));
    assert!(page.contains("turns: transcript turns that mention the note, already redacted"));
    assert!(page.contains("review 01JCA5ZB3K9V7Q2M4N6P8R0T1W: confirm, 2026-11-06"));
}

#[test]
fn a_pass_list_has_no_backticks() {
    let repo = Repo::with_packs(&["adr-status"]);
    for name in [PACK, "adr-status"] {
        repo.add_entry(name, name);
    }
    repo.add_review("01JCA5ZB3K9V7Q2M4N6P8R0T1W", PACK, Verdict::Confirm);
    repo.add_review("01JCA5ZB3K9V7Q2M4N6P8R0T1Y", "adr-status", Verdict::Confirm);
    repo.commit_all("entries");
    let out = repo.root().join("out");
    let output = repo.run(&["build", "--offline", "--out", out.to_str().unwrap()]);
    assert!(output.status.success(), "{output:?}");
    let page = fs::read_to_string(out.join("packs/adr-status.html")).unwrap();
    assert!(page.contains("<li>human_confirmed: text a human restored with cyber revert</li>"));
    let mut passes = 0;
    for (at, _) in page.match_indices("<h2>Pass ") {
        let end = at + page[at..].find("</section>").unwrap();
        let section = &page[at..end];
        assert!(!section.contains('`'), "{section}");
        passes += 1;
    }
    assert!(passes > 0, "{page}");
}

#[test]
fn the_landing_page_is_the_index_and_links_inside_the_site() {
    let (repo, out) = site_repo();
    let landing = fs::read_to_string(out.join("index.html")).unwrap();
    assert!(landing.contains("<title>Cyber: one brain, many agents</title>"));
    assert!(landing.contains(
        "<h1 id=\"hero-h\"><span class=\"l1\">Correct an agent once.</span> <span class=\"l2\">"
    ));
    assert!(landing.contains("assets/card-site.png\""));
    assert!(landing.contains("href=\"landing.css\""));
    for href in [
        "packs.html",
        "docs/index.html",
        "docs/install.html",
        "https://github.com/VanitasCaesar1/cyber",
    ] {
        assert!(landing.contains(&format!("href=\"{href}\"")), "{href}");
    }
    assert!(landing.contains("aria-current=\"page\""));

    let bare = repo.root().join("bare");
    let output = repo.run(&["build", "--offline", "--out", bare.to_str().unwrap()]);
    assert!(output.status.success(), "{output:?}");
    assert!(bare.join("packs.html").is_file());
    assert!(!bare.join("index.html").exists());
}

#[test]
fn no_page_runs_script_or_reaches_another_host() {
    let (_repo, out) = site_repo();
    let all = pages(&out);
    assert_eq!(all.len(), 6);
    for (path, html) in &all {
        let mut lower = html.to_ascii_lowercase();
        if path.ends_with("index.html") {
            let own = "<script src=\"landing.js\" defer></script>";
            assert_eq!(lower.matches(own).count(), 1, "{path}: {own}");
            lower = lower.replace(own, "");
            assert!(lower.contains("script-src 'self'"), "{path}");
            assert!(lower.contains("style-src 'self';"), "{path}");
        }
        assert!(!lower.contains("<script"), "{path}");
        assert!(!lower.contains("javascript:"), "{path}");
        assert!(
            !lower.contains(" onload=") && !lower.contains(" onclick="),
            "{path}"
        );
        assert!(
            !lower.contains("<style") && !lower.contains(" style=\""),
            "{path}"
        );
        assert!(
            lower.contains("http-equiv=\"content-security-policy\""),
            "{path}"
        );
        let mut links = 0;
        for attribute in ["href=\"", "src=\""] {
            for part in html.split(attribute).skip(1) {
                let value = part.split('"').next().unwrap();
                links += 1;
                let relative = !value.contains(':') && !value.starts_with("//");
                let own_site = value.starts_with("https://vanitascaesar1.github.io/cyber/");
                assert!(
                    relative || own_site || value.starts_with("https://github.com/"),
                    "{path}: {value}"
                );
            }
        }
        assert!(links > 5, "{path}: {links}");
    }
}

#[test]
fn a_description_with_a_script_renders_escaped() {
    let (_repo, out) = site_repo();
    let page = fs::read_to_string(out.join("packs/gotchas.html")).unwrap();
    assert!(!page.contains(SCRIPT), "the script is raw in the page");
    assert!(!page.contains("<script>"));
    assert!(
        page.contains("<p class=\"hp-desc\">&lt;script&gt;alert(1)&lt;/script&gt;</p>"),
        "{page}"
    );
    assert!(page.contains("description = &quot;&lt;script&gt;alert(1)&lt;/script&gt;&quot;"));
    let index: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("index.json")).unwrap()).unwrap();
    assert!(index["packs"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["description"] == SCRIPT));
}

#[test]
fn a_theme_pack_is_listed_on_the_themes_page_with_its_files_and_versions() {
    let (repo, out) = site_repo();
    let themes = fs::read_to_string(out.join("themes.html")).unwrap();
    assert!(themes.contains("<body class=\"hp-page hp-page-registry-themes\">"));
    assert!(themes.contains("1 theme pack"));
    assert!(themes.contains("href=\"packs/paper.html\""));
    assert!(themes.contains("hp-item-theme"));
    assert!(!themes.contains("packs/gotchas.html"));
    let index = fs::read_to_string(out.join("packs.html")).unwrap();
    assert!(index.contains("href=\"themes.html\""));
    assert!(index.contains("href=\"packs/paper.html\""));
    assert!(index.contains("theme pack"));

    let page = fs::read_to_string(out.join("packs/paper.html")).unwrap();
    let css = fs::read(repo.root().join("packs/paper/theme.css")).unwrap();
    let json = fs::read(repo.root().join("packs/paper/theme.json")).unwrap();
    assert!(page.contains(&format!(
        "<li>theme web: theme.css, contract 1, {} bytes</li>",
        css.len()
    )));
    assert!(page.contains(&format!(
        "<li>theme desktop: theme.json, format 1, {} bytes</li>",
        json.len()
    )));
    assert!(page.contains("<h2>theme.css ("));
    assert!(page.contains("<h2>theme.json ("));
    assert!(!page.contains("<h2>Pass "));
    assert!(page.contains("web and desktop theme"));

    let index: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("index.json")).unwrap()).unwrap();
    let paper = index["packs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "paper")
        .unwrap();
    assert_eq!(paper["kind"], "theme");
    assert_eq!(paper["theme_contract"], 1);
    assert_eq!(paper["desktop_theme_format"], 1);
    assert_eq!(paper["passes"], serde_json::json!([]));
    assert!(paper["files"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f["path"] == "theme.css" && f["bytes"] == css.len()));

    let check = repo.run(&["check", "--offline"]);
    assert!(check.status.success(), "{check:?}");
    assert!(text(&check).contains("ok paper"), "{}", text(&check));
}

#[test]
fn a_theme_pack_needs_a_licence_and_obeys_the_theme_rules() {
    let mut repo = Repo::with_packs(&["paper"]);
    repo.edit_pack(
        "paper",
        "theme.css",
        "--hp-text: #2b2620;",
        "--hp-text: #f4eddc;",
    );
    fs::remove_file(repo.root().join("packs/paper/LICENSE")).unwrap();
    repo.commit_all("no licence");
    repo.commit = git(repo.root(), &["rev-parse", "HEAD"]);
    repo.add_entry("paper", "paper");
    repo.commit_all("entry");
    let check = repo.run(&["check", "--offline"]);
    assert_eq!(check.status.code(), Some(1), "{check:?}");
    let stdout = text(&check);
    assert!(
        stdout.contains("error paper: LICENSE: missing (LICENSE or LICENSE.md)"),
        "{stdout}"
    );
    assert!(stdout.contains("error paper: theme.css:"), "{stdout}");
    assert!(!stdout.contains("fixture test"), "{stdout}");
}

#[test]
fn the_pages_use_only_contract_classes_and_properties() {
    let (_repo, out) = site_repo();
    for (path, html) in pages(&out) {
        if html.contains("href=\"landing.css\"") {
            continue;
        }
        let body_pages: Vec<String> = cyber_theme::PAGES
            .iter()
            .map(|name| format!("hp-page-{name}"))
            .collect();
        let mut used = 0;
        for part in html.split("class=\"").skip(1) {
            for class in part.split('"').next().unwrap().split_whitespace() {
                used += 1;
                assert!(
                    cyber_theme::CLASSES.contains(&class) || body_pages.iter().any(|p| p == class),
                    "{path}: {class} is not a class of the contract"
                );
            }
        }
        let least = if path == "index.html" { 15 } else { 20 };
        assert!(used > least, "{path}: {used}");
        if path == "index.html" {
            assert!(
                html.contains("<body class=\"hp-page hp-page-about\">"),
                "{path}"
            );
        } else {
            assert!(
                html.contains("hp-page-registry-"),
                "{path} has no registry page class"
            );
        }
    }

    let css = fs::read_to_string(source_root().join("registry/site/registry.css")).unwrap();
    let mut properties = 0;
    for part in css.split("--").skip(1) {
        let name: String = part
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect();
        let property = format!("--{name}");
        properties += 1;
        assert!(
            cyber_theme::PROPERTIES.contains(&property.as_str()),
            "{property} is not a property of the contract"
        );
    }
    assert!(properties > 3);
    assert!(!css.contains("url("));
    assert!(!css.contains("@import"));
    assert!(!css.contains("!important"));
    for (index, _) in css.match_indices('#') {
        let digits = css[index + 1..]
            .chars()
            .take_while(char::is_ascii_hexdigit)
            .count();
        assert!(digits < 3, "a colour literal in registry.css at {index}");
    }
    for forbidden in ["font-family: ", "rgb(", "hsl("] {
        for line in css.lines().filter(|l| l.contains(forbidden)) {
            assert!(
                line.contains("var(--hp-"),
                "registry.css sets its own value: {line}"
            );
        }
    }
}

#[test]
fn the_site_theme_is_a_theme_any_member_could_share() {
    let css = fs::read_to_string(source_root().join("registry/site/theme.css")).unwrap();
    cyber_theme::check_theme_pack_css(&css).unwrap();
}

#[test]
fn build_refuses_a_site_theme_that_breaks_the_shared_rules() {
    let repo = Repo::with_packs(&[]);
    fs::write(
        repo.root().join("registry/site/theme.css"),
        ":root { --hp-text: #fafafa; --hp-content-bg: #ffffff; }\n",
    )
    .unwrap();
    let out = repo.root().join("out");
    let output = repo.run(&["build", "--offline", "--out", out.to_str().unwrap()]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("registry/site/theme.css:1:"), "{stderr}");
    assert!(!out.exists());
}
