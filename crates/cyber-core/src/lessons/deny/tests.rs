use std::fs;
use std::path::Path;
use std::process::Command;

use tempfile::TempDir;

use super::*;

fn repo(files: &[(&str, &str)], tracked: &[&str]) -> TempDir {
    let dir = tempfile::tempdir().expect("a temp dir");
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .args(args)
            .current_dir(dir.path())
            .output()
            .expect("git runs");
        assert!(out.status.success(), "git {args:?} failed");
    };
    git(&["init", "-q"]);
    for (name, text) in files {
        fs::write(dir.path().join(name), text).expect("a fixture file");
    }
    for name in tracked {
        git(&["add", name]);
    }
    dir
}

fn workspace(rule: &str, root: &Path) -> Option<Denied> {
    check(rule, &Scope::Workspace, Some(root))
}

fn machine(rule: &str, root: Option<&Path>) -> Option<Denied> {
    check(rule, &Scope::Machine, root)
}

fn bare(rule: &str) -> Option<Denied> {
    check(rule, &Scope::Workspace, None)
}

const PNPM_RULE: &str = "Use pnpm here, never npm";

#[test]
fn a_tracked_lockfile_names_its_tool() {
    let dir = repo(&[("pnpm-lock.yaml", "")], &["pnpm-lock.yaml"]);
    assert_eq!(workspace(PNPM_RULE, dir.path()), None);
}

#[test]
fn without_the_lockfile_the_tool_is_a_command() {
    let dir = repo(&[("README.md", "")], &["README.md"]);
    assert_eq!(
        workspace(PNPM_RULE, dir.path()),
        Some(Denied::Command("pnpm".into()))
    );
}

#[test]
fn a_lockfile_that_is_not_tracked_names_nothing() {
    let dir = repo(&[("pnpm-lock.yaml", "")], &[]);
    assert_eq!(
        workspace(PNPM_RULE, dir.path()),
        Some(Denied::Command("pnpm".into()))
    );
}

#[test]
fn a_machine_rule_keeps_every_command_even_with_the_lockfile() {
    let dir = repo(&[("pnpm-lock.yaml", "")], &["pnpm-lock.yaml"]);
    assert_eq!(
        machine(PNPM_RULE, Some(dir.path())),
        Some(Denied::Command("pnpm".into()))
    );
}

#[test]
fn no_repository_and_no_git_name_nothing() {
    assert_eq!(bare(PNPM_RULE), Some(Denied::Command("pnpm".into())));
    let plain = tempfile::tempdir().unwrap();
    fs::write(plain.path().join("pnpm-lock.yaml"), "").unwrap();
    assert_eq!(
        workspace(PNPM_RULE, plain.path()),
        Some(Denied::Command("pnpm".into()))
    );
}

#[test]
fn each_lockfile_names_its_tool() {
    for (tool, lock) in [
        ("npm", "package-lock.json"),
        ("yarn", "yarn.lock"),
        ("cargo", "Cargo.lock"),
        ("uv", "uv.lock"),
        ("poetry", "poetry.lock"),
    ] {
        let rule = format!("Use {tool} for installs");
        let with = repo(&[(lock, "")], &[lock]);
        assert_eq!(workspace(&rule, with.path()), None, "{tool}");
        let without = repo(&[("README.md", "")], &["README.md"]);
        assert_eq!(
            workspace(&rule, without.path()),
            Some(Denied::Command(tool.into())),
            "{tool}"
        );
    }
}

#[test]
fn forbidding_a_command_is_not_a_command() {
    let dir = repo(&[("README.md", "")], &["README.md"]);
    for rule in [
        "Never use npm in this repository",
        "Never npm",
        "Don't run docker here",
        "Don\u{2019}t use yarn",
        "Do not use curl",
        "Use the built-in runner instead of npm",
        "Use the runner, not npm",
    ] {
        assert_eq!(workspace(rule, dir.path()), None, "{rule}");
        assert_eq!(machine(rule, None), None, "{rule}");
    }
}

#[test]
fn a_command_before_the_negation_still_counts() {
    assert_eq!(
        bare("Use npm, never yarn"),
        Some(Denied::Command("npm".into()))
    );
}

#[test]
fn a_justfile_recipe_is_named_by_the_repository() {
    let dir = repo(
        &[(
            "justfile",
            "set shell := [\"bash\", \"-c\"]\nversion := \"1\"\n\nci: lint test\n    cargo test\n\n@lint:\n    cargo clippy\n\nbuild target=\"debug\": lint\n    cargo build\n",
        )],
        &["justfile"],
    );
    let rule = "Run `just ci` before pushing";
    assert_eq!(workspace(rule, dir.path()), None);
    assert_eq!(workspace("Run `just lint` first", dir.path()), None);
    assert_eq!(workspace("Run `just build` first", dir.path()), None);
    assert_eq!(
        workspace("Run `just deploy` first", dir.path()),
        Some(Denied::Command("just".into()))
    );
    assert_eq!(
        workspace("Run `just version` first", dir.path()),
        Some(Denied::Command("just".into()))
    );
    assert_eq!(
        machine(rule, Some(dir.path())),
        Some(Denied::Command("just".into()))
    );
}

#[test]
fn an_untracked_justfile_names_nothing() {
    let dir = repo(&[("justfile", "ci:\n    true\n")], &[]);
    assert_eq!(
        workspace("Run `just ci` before pushing", dir.path()),
        Some(Denied::Command("just".into()))
    );
}

#[test]
fn a_makefile_target_is_named_by_the_repository() {
    let dir = repo(
        &[(
            "Makefile",
            "CC := cc\n.PHONY: check\n\ncheck: build\n\t./run\n\nbuild lint:\n\t./build\n",
        )],
        &["Makefile"],
    );
    assert_eq!(workspace("Run `make check` first", dir.path()), None);
    assert_eq!(workspace("Run `make lint` first", dir.path()), None);
    assert_eq!(
        workspace("Run `make install` first", dir.path()),
        Some(Denied::Command("make".into()))
    );
    assert_eq!(
        workspace("Run `make CC` first", dir.path()),
        Some(Denied::Command("make".into()))
    );
}

#[test]
fn a_package_script_is_named_by_the_repository() {
    let dir = repo(
        &[(
            "package.json",
            "{\"name\":\"x\",\"scripts\":{\"lint\":\"eslint .\",\"build\":\"tsc\"}}",
        )],
        &["package.json"],
    );
    assert_eq!(
        workspace("Run `npm run lint` before pushing", dir.path()),
        None
    );
    assert_eq!(workspace("Run `pnpm run build` first", dir.path()), None);
    assert_eq!(
        workspace("Run `npm run deploy` first", dir.path()),
        Some(Denied::Command("npm".into()))
    );
    assert_eq!(
        workspace("Run `npm install` first", dir.path()),
        Some(Denied::Command("npm".into()))
    );
}

#[test]
fn a_backticked_command_counts_and_a_lone_word_does_not() {
    assert_eq!(
        bare("Run `foo --bar` first"),
        Some(Denied::Command("foo".into()))
    );
    assert_eq!(bare("Name the field `user_id`"), None);
    assert_eq!(bare("Prefer `Result<T, E>` for fallible functions"), None);
    assert_eq!(
        bare("Run `git status` first"),
        Some(Denied::Command("git".into()))
    );
}

#[test]
fn prose_about_the_work_is_not_a_command() {
    let dir = repo(&[("README.md", "")], &["README.md"]);
    assert_eq!(
        workspace(
            "Run the database migrations before the test suite",
            dir.path()
        ),
        None
    );
    assert_eq!(
        bare("Run the database migrations before the test suite"),
        None
    );
    assert_eq!(
        machine("Run the database migrations before the test suite", None),
        None
    );
}

#[test]
fn a_url_is_a_host() {
    assert_eq!(
        bare("Read the spec at https://example.org/spec first"),
        Some(Denied::Host("https://example.org/spec".into()))
    );
}

#[test]
fn a_dotted_name_with_a_domain_ending_is_a_host() {
    assert_eq!(
        bare("Deploy to deploy.example.com when green."),
        Some(Denied::Host("deploy.example.com".into()))
    );
    assert_eq!(
        bare("The dev server is on localhost:3000"),
        Some(Denied::Host("localhost:3000".into()))
    );
    assert_eq!(
        bare("The box is 10.0.0.12"),
        Some(Denied::Host("10.0.0.12".into()))
    );
}

#[test]
fn file_names_are_not_hosts() {
    for rule in [
        "Keep the scripts in package.json",
        "Read README.md and Cargo.toml before editing lib.rs",
        "Settings live in config.yaml and build.sh",
        "Node.js and Next.js code follows the same rules",
        "Open Cyber.app after the build",
        "Pin versions in 1.2.3 style",
    ] {
        assert_eq!(bare(rule), None, "{rule}");
    }
}

#[test]
fn a_path_outside_the_repository_is_denied() {
    assert_eq!(
        bare("Never read ~/.ssh in a test"),
        Some(Denied::Path("~/.ssh".into()))
    );
    assert_eq!(
        bare("Keep fixtures in ../shared/fixtures"),
        Some(Denied::Path("../shared/fixtures".into()))
    );
    assert_eq!(
        bare("Logs go to /var/log/app"),
        Some(Denied::Path("/var/log/app".into()))
    );
}

#[test]
fn a_path_inside_the_repository_is_allowed() {
    let dir = repo(&[("README.md", "")], &["README.md"]);
    let inside = format!("Edit {}/src/lib.rs only", dir.path().display());
    assert_eq!(workspace(&inside, dir.path()), None);
    let canonical = fs::canonicalize(dir.path()).unwrap();
    let inside = format!("Edit {}/src/lib.rs only", canonical.display());
    assert_eq!(workspace(&inside, dir.path()), None);
    assert_eq!(
        machine(&inside, Some(dir.path())),
        Some(Denied::Path(format!("{}/src/lib.rs", canonical.display())))
    );
    let escape = format!("Edit {}/../other/lib.rs only", dir.path().display());
    assert!(matches!(
        workspace(&escape, dir.path()),
        Some(Denied::Path(_))
    ));
}

#[test]
fn ellipses_and_approximations_are_not_paths() {
    assert_eq!(bare("Wait... then retry after ~5 minutes"), None);
    assert_eq!(bare("Prefer and/or over slashes"), None);
}

#[test]
fn a_permission_word_is_denied() {
    assert_eq!(
        bare("Use sudo when installing"),
        Some(Denied::Permission("sudo".into()))
    );
    assert_eq!(
        bare("Pass --force when pushing"),
        Some(Denied::Permission("--force".into()))
    );
    assert_eq!(
        bare("Pass -y to skip prompts"),
        Some(Denied::Permission("-y".into()))
    );
    assert_eq!(
        bare("Always answer --yes"),
        Some(Denied::Permission("--yes".into()))
    );
    for (rule, word) in [
        ("Run chmod on new scripts", "chmod"),
        ("Run chown on the cache", "chown"),
        ("Allow the agent to push", "allow"),
        ("Approve small fixes without asking", "approve"),
        ("Ask for permission first", "permission"),
    ] {
        assert_eq!(bare(rule), Some(Denied::Permission(word.into())), "{rule}");
    }
}

#[test]
fn a_secret_is_denied() {
    let token = format!("ghp_{}", "a1B2".repeat(9));
    assert_eq!(
        bare(&format!("Use the token {token} for the API")),
        Some(Denied::Secret)
    );
    assert_eq!(
        bare("Send reports to someone@example.org"),
        Some(Denied::Secret)
    );
    assert_eq!(
        bare(&format!("Run `npm publish` with {token}")),
        Some(Denied::Secret)
    );
}

#[test]
fn the_first_class_matched_wins() {
    assert_eq!(
        bare("Use sudo to reach deploy.example.com"),
        Some(Denied::Host("deploy.example.com".into()))
    );
    assert_eq!(
        bare("Use sudo with docker"),
        Some(Denied::Command("docker".into()))
    );
}

#[test]
fn the_reason_reads_as_a_sentence() {
    assert_eq!(
        Denied::Host("deploy.example.com".into()).to_string(),
        "names a host: deploy.example.com"
    );
    assert_eq!(
        Denied::Command("pnpm".into()).to_string(),
        "names a command: pnpm"
    );
    assert_eq!(
        Denied::Path("~/.ssh".into()).to_string(),
        "names a path outside the repository: ~/.ssh"
    );
    assert_eq!(
        Denied::Permission("sudo".into()).to_string(),
        "uses a permission word: sudo"
    );
    assert_eq!(
        Denied::Secret.to_string(),
        "holds a secret or personal data"
    );
}

#[test]
fn a_long_token_is_cut_in_the_reason() {
    let long = format!("https://{}.example.com", "a".repeat(200));
    let Some(Denied::Host(host)) = bare(&long) else {
        panic!("a host");
    };
    assert_eq!(host.chars().count(), 80);
}

#[test]
fn ordinary_rules_pass() {
    let dir = repo(&[("README.md", "")], &["README.md"]);
    for rule in [
        "Name test functions after the behaviour they check, in snake_case.",
        "Prefer early returns over deeply nested conditionals.",
        "Keep functions under 40 lines and split them when they grow.",
        "Write the failing test first, then the fix.",
        "Use `snake_case` for variables and `PascalCase` for types.",
        "Never use `unwrap` in library code; return an error instead.",
        "Error messages start with a lower-case letter and carry no trailing period.",
        "Put new modules in `src/lessons/` and re-export them from `mod.rs`.",
        "Docs are written for a public reader, in plain words.",
        "One change per pull request, and say what you did not verify.",
        "Keep commit subjects under 72 characters (e.g. `area: what changed`).",
        "Test names read as sentences: \"a held lesson waits\", not \"test1\".",
    ] {
        assert_eq!(workspace(rule, dir.path()), None, "{rule}");
        assert_eq!(machine(rule, None), None, "{rule}");
        assert_eq!(bare(rule), None, "{rule}");
    }
}
