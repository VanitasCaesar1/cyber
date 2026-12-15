use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct World {
    _keep: tempfile::TempDir,
    user: PathBuf,
    home: PathBuf,
    alpha: PathBuf,
    beta: PathBuf,
    elsewhere: PathBuf,
}

fn run(home: &Path, user: &Path, cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cyber"))
        .args(args)
        .current_dir(cwd)
        .env("CYBER_HOME", home)
        .env("HOME", user)
        .env("CODEX_HOME", user.join(".codex"))
        .env("CLAUDE_CONFIG_DIR", user.join(".claude"))
        .env("XDG_CONFIG_HOME", user.join(".config"))
        .env("PATH", "/usr/bin:/bin")
        .env_remove("RUST_LOG")
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn set_up(user: &Path, root: &Path, name: &str, marker: &str) -> PathBuf {
    let workspace = root.join(name);
    fs::create_dir_all(&workspace).unwrap();
    let home = root.join(format!("{name}-home"));
    let out = run(
        &home,
        user,
        root,
        &[
            "init",
            "--workspace",
            workspace.to_str().unwrap(),
            "--notes-dir",
            "brain",
            "--entry-note",
            "brain/START HERE.md",
        ],
    );
    assert!(out.status.success(), "{}", text(&out.stderr));
    fs::create_dir_all(workspace.join("brain")).unwrap();
    fs::write(
        workspace.join("brain/START HERE.md"),
        format!("# Start\n\nThe marker is {marker}.\n"),
    )
    .unwrap();
    fs::canonicalize(&workspace).unwrap()
}

fn world(with_second: bool) -> World {
    let keep = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(keep.path()).unwrap();
    let user = root.join("user");
    fs::create_dir_all(&user).unwrap();
    let alpha = set_up(&user, &root, "alpha", "ALPHA");
    let beta = set_up(&user, &root, "beta", "BETA");
    let home = root.join("home");
    fs::create_dir_all(&home).unwrap();
    let mut config = format!("workspace = \"{}\"\n", alpha.display());
    if with_second {
        config.push_str(&format!(
            "\n[[workspaces]]\npath = \"{}\"\n",
            beta.display()
        ));
    }
    fs::write(home.join("config.toml"), config).unwrap();
    let elsewhere = root.join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    World {
        _keep: keep,
        user,
        home,
        alpha,
        beta,
        elsewhere,
    }
}

impl World {
    fn run(&self, cwd: &Path, args: &[&str]) -> Output {
        run(&self.home, &self.user, cwd, args)
    }

    fn refusal(&self, cwd: &Path, args: &[&str]) -> String {
        let out = self.run(cwd, args);
        assert!(!out.status.success(), "{args:?} should refuse");
        text(&out.stderr)
    }

    fn assert_lists_both_and_names_the_flag(&self, why: &str) {
        assert!(why.contains("--workspace"), "{why}");
        assert!(why.contains(self.alpha.to_str().unwrap()), "{why}");
        assert!(why.contains(self.beta.to_str().unwrap()), "{why}");
    }
}

#[test]
fn a_command_that_reads_picks_the_flag_then_the_serving_folder_then_refuses() {
    let w = world(true);
    let by_flag = w.run(
        &w.elsewhere,
        &[
            "brief",
            "--task",
            "x",
            "--workspace",
            w.beta.to_str().unwrap(),
        ],
    );
    assert!(by_flag.status.success(), "{}", text(&by_flag.stderr));
    assert!(text(&by_flag.stdout).contains("BETA"));
    let by_folder = w.run(&w.beta.join("brain"), &["brief", "--task", "x"]);
    assert!(by_folder.status.success(), "{}", text(&by_folder.stderr));
    assert!(text(&by_folder.stdout).contains("BETA"));
    let first = w.run(&w.alpha, &["brief", "--task", "x"]);
    assert!(text(&first.stdout).contains("ALPHA"));
    let flag_over_folder = w.run(
        &w.alpha,
        &[
            "brief",
            "--task",
            "x",
            "--workspace",
            w.beta.to_str().unwrap(),
        ],
    );
    assert!(text(&flag_over_folder.stdout).contains("BETA"));
    let why = w.refusal(&w.elsewhere, &["brief", "--task", "x"]);
    w.assert_lists_both_and_names_the_flag(&why);
}

#[test]
fn a_flag_naming_a_folder_that_is_not_a_workspace_is_refused_with_the_list() {
    let w = world(true);
    let why = w.refusal(
        &w.alpha,
        &[
            "brief",
            "--task",
            "x",
            "--workspace",
            w.elsewhere.to_str().unwrap(),
        ],
    );
    assert!(why.contains("is not a workspace of this home"), "{why}");
    w.assert_lists_both_and_names_the_flag(&why);
}

#[test]
fn a_command_that_writes_picks_and_refuses_the_same_way() {
    let w = world(true);
    let receipt = "01M6X6VZNTGPYXYWFBCW5RQFXH";
    let why = w.refusal(&w.elsewhere, &["revert", receipt]);
    w.assert_lists_both_and_names_the_flag(&why);
    let past_the_pick = w.refusal(
        &w.elsewhere,
        &["revert", receipt, "--workspace", w.beta.to_str().unwrap()],
    );
    assert!(!past_the_pick.contains("--workspace"), "{past_the_pick}");
}

#[test]
fn a_command_that_recovers_installs_picks_and_refuses_the_same_way() {
    let w = world(true);
    let why = w.refusal(&w.elsewhere, &["packs", "list"]);
    w.assert_lists_both_and_names_the_flag(&why);
    for (cwd, flag) in [
        (&w.elsewhere, Some(w.alpha.clone())),
        (&w.beta, None),
        (&w.alpha, None),
    ] {
        let mut args = vec!["packs", "list"];
        let flagged;
        if let Some(path) = &flag {
            flagged = path.to_str().unwrap().to_owned();
            args.extend(["--workspace", flagged.as_str()]);
        }
        let out = w.run(cwd, &args);
        assert!(out.status.success(), "{}", text(&out.stderr));
        assert!(text(&out.stdout).contains("core"), "{}", text(&out.stdout));
    }
}

#[test]
fn a_command_whose_workspace_is_optional_picks_too() {
    let w = world(true);
    let why = w.refusal(&w.elsewhere, &["accept", "--list"]);
    w.assert_lists_both_and_names_the_flag(&why);
    let out = w.run(
        &w.elsewhere,
        &["accept", "--list", "--workspace", w.beta.to_str().unwrap()],
    );
    assert!(out.status.success(), "{}", text(&out.stderr));
    let why = w.refusal(&w.elsewhere, &["guard", "status"]);
    w.assert_lists_both_and_names_the_flag(&why);
    let out = w.run(
        &w.elsewhere,
        &["guard", "status", "--workspace", w.alpha.to_str().unwrap()],
    );
    assert!(out.status.success(), "{}", text(&out.stderr));
}

#[test]
fn an_enum_command_and_the_log_pick_in_every_form() {
    let w = world(true);
    let why = w.refusal(&w.elsewhere, &["log", "--stdout"]);
    w.assert_lists_both_and_names_the_flag(&why);
    let why = w.refusal(&w.elsewhere, &["view", "counts"]);
    w.assert_lists_both_and_names_the_flag(&why);
    let why = w.refusal(
        &w.elsewhere,
        &["session", "start", "--tool", "codex", "--session", "s1"],
    );
    w.assert_lists_both_and_names_the_flag(&why);
    let out = w.run(
        &w.elsewhere,
        &[
            "view",
            "counts",
            "--json",
            "--workspace",
            w.beta.to_str().unwrap(),
        ],
    );
    assert!(out.status.success(), "{}", text(&out.stderr));
    let out = w.run(
        &w.elsewhere,
        &[
            "session",
            "start",
            "--tool",
            "codex",
            "--session",
            "s1",
            "--workspace",
            w.beta.to_str().unwrap(),
        ],
    );
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(w.beta.join(".cyber/sessions").is_dir());
    assert!(!w.alpha.join(".cyber/sessions").is_dir());
}

#[test]
fn with_one_workspace_no_flag_is_needed_and_a_stranger_is_still_refused() {
    let w = world(false);
    let out = w.run(&w.elsewhere, &["brief", "--task", "x"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(text(&out.stdout).contains("ALPHA"));
    let why = w.refusal(
        &w.elsewhere,
        &[
            "brief",
            "--task",
            "x",
            "--workspace",
            w.beta.to_str().unwrap(),
        ],
    );
    assert!(why.contains("is not a workspace of this home"), "{why}");
    assert!(why.contains(w.alpha.to_str().unwrap()), "{why}");
}

#[test]
fn with_no_workspace_a_command_that_needs_one_says_so_as_before() {
    let w = world(false);
    fs::write(w.home.join("config.toml"), "").unwrap();
    let why = w.refusal(&w.elsewhere, &["brief", "--task", "x"]);
    assert!(why.contains("no notes folder yet"), "{why}");
    assert!(!why.contains("is not a workspace"), "{why}");
}

#[test]
fn a_config_listing_one_path_twice_is_refused_by_every_command() {
    let w = world(true);
    fs::write(
        w.home.join("config.toml"),
        format!(
            "workspace = \"{0}\"\n\n[[workspaces]]\npath = \"{0}\"\n",
            w.alpha.display()
        ),
    )
    .unwrap();
    let why = w.refusal(&w.alpha, &["brief", "--task", "x"]);
    assert!(why.contains("twice"), "{why}");
}
