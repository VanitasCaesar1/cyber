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

fn hook(w: &World, cwd: &Path, id: &str) -> Output {
    use std::io::Write as _;
    use std::process::Stdio;
    let payload = format!(
        "{{\"session_id\":\"{id}\",\"hook_event_name\":\"SessionStart\",\"source\":\"startup\",\"cwd\":\"{}\"}}",
        cwd.display()
    );
    let mut child = Command::new(env!("CARGO_BIN_EXE_cyber"))
        .args(["hook", "session-start"])
        .current_dir(&w.elsewhere)
        .env("CYBER_HOME", &w.home)
        .env("HOME", &w.user)
        .env("CODEX_HOME", w.user.join(".codex"))
        .env("CLAUDE_CONFIG_DIR", w.user.join(".claude"))
        .env("XDG_CONFIG_HOME", w.user.join(".config"))
        .env("PATH", "/usr/bin:/bin")
        .env_remove("RUST_LOG")
        .env_remove("CLAUDE_PROJECT_DIR")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(payload.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn recorded(workspace: &Path, id: &str) -> bool {
    workspace
        .join(".cyber/sessions")
        .join(format!("{id}.json"))
        .is_file()
}

fn git_repo(at: &Path, origin: &str) {
    fs::create_dir_all(at.join(".git")).unwrap();
    fs::write(
        at.join(".git/config"),
        format!("[remote \"origin\"]\n\turl = {origin}\n"),
    )
    .unwrap();
}

fn git_worktree(wt: &Path, main: &Path, name: &str) {
    let git = main.join(".git/worktrees").join(name);
    fs::create_dir_all(&git).unwrap();
    fs::create_dir_all(wt).unwrap();
    fs::write(wt.join(".git"), format!("gitdir: {}\n", git.display())).unwrap();
    fs::write(
        git.join("gitdir"),
        format!("{}\n", wt.join(".git").display()),
    )
    .unwrap();
    fs::write(git.join("commondir"), "../..\n").unwrap();
}

#[test]
fn a_start_hook_serves_the_workspace_of_the_folder_and_records_the_session_there() {
    let w = world(true);
    let out = hook(&w, &w.beta.join("brain"), "in-beta");
    assert!(out.status.success(), "{}", text(&out.stderr));
    let printed = text(&out.stdout);
    assert!(
        printed.contains("BETA") && !printed.contains("ALPHA"),
        "{printed}"
    );
    assert!(recorded(&w.beta, "in-beta") && !recorded(&w.alpha, "in-beta"));

    let out = hook(&w, &w.alpha, "in-alpha");
    let printed = text(&out.stdout);
    assert!(
        printed.contains("ALPHA") && !printed.contains("BETA"),
        "{printed}"
    );
    assert!(recorded(&w.alpha, "in-alpha") && !recorded(&w.beta, "in-alpha"));

    let out = hook(&w, &w.elsewhere, "nowhere");
    let printed = text(&out.stdout);
    assert!(
        !printed.contains("ALPHA") && !printed.contains("BETA"),
        "{printed}"
    );
    assert!(!recorded(&w.alpha, "nowhere") && !recorded(&w.beta, "nowhere"));
}

#[test]
fn a_worktree_of_a_repository_under_the_second_workspace_gets_that_workspaces_block() {
    let w = world(true);
    let main = w.beta.join("app");
    git_repo(&main, "git@github.com:acme/app.git");
    let wt = w.elsewhere.join("t3/app-fix");
    git_worktree(&wt, &main, "fix");
    let out = hook(&w, &wt, "wt");
    assert!(out.status.success(), "{}", text(&out.stderr));
    let printed = text(&out.stdout);
    assert!(
        printed.contains("BETA") && !printed.contains("ALPHA"),
        "{printed}"
    );
    assert!(recorded(&w.beta, "wt") && !recorded(&w.alpha, "wt"));

    let stray = w.elsewhere.join("clone");
    git_repo(&stray, "git@github.com:acme/app.git");
    let out = hook(&w, &stray, "stray");
    let printed = text(&out.stdout);
    assert!(
        !printed.contains("BETA") && !printed.contains("ALPHA"),
        "{printed}"
    );
}

#[test]
fn a_nested_workspace_serves_its_own_folder_and_the_outer_the_rest() {
    let w = world(false);
    let inner = w.alpha.join("team");
    fs::create_dir_all(inner.join("brain")).unwrap();
    fs::create_dir_all(inner.join(".cyber")).unwrap();
    fs::copy(
        w.beta.join(".cyber/cyber.toml"),
        inner.join(".cyber/cyber.toml"),
    )
    .unwrap();
    fs::write(
        inner.join("brain/START HERE.md"),
        "# Start\n\nThe marker is INNER.\n",
    )
    .unwrap();
    let mut config = fs::read_to_string(w.home.join("config.toml")).unwrap();
    config.push_str(&format!(
        "\n[[workspaces]]\npath = \"{}\"\n",
        inner.display()
    ));
    fs::write(w.home.join("config.toml"), config).unwrap();

    let out = hook(&w, &inner.join("work"), "deep");
    let printed = text(&out.stdout);
    assert!(
        printed.contains("INNER") && !printed.contains("ALPHA"),
        "{printed}"
    );
    assert!(recorded(&inner, "deep") && !recorded(&w.alpha, "deep"));
    let out = hook(&w, &w.alpha.join("docs"), "shallow");
    let printed = text(&out.stdout);
    assert!(
        printed.contains("ALPHA") && !printed.contains("INNER"),
        "{printed}"
    );
    assert!(recorded(&w.alpha, "shallow"));
}

#[test]
fn an_entry_whose_folder_is_missing_does_not_stop_the_others_from_serving() {
    let w = world(true);
    let mut config = fs::read_to_string(w.home.join("config.toml")).unwrap();
    let gone = w.elsewhere.join("unmounted");
    config.push_str(&format!(
        "\n[[workspaces]]\npath = \"{}\"\n",
        gone.display()
    ));
    fs::write(w.home.join("config.toml"), config).unwrap();
    let started = std::time::Instant::now();
    let out = hook(&w, &w.beta, "ok");
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(text(&out.stdout).contains("BETA"));
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
    let out = hook(&w, &gone.join("x"), "inside-the-gone-one");
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(!gone.exists());
}

fn workspace_id(root: &Path) -> String {
    fs::read_to_string(root.join(".cyber/cyber.toml"))
        .unwrap()
        .lines()
        .find_map(|l| l.strip_prefix("workspace_id = \""))
        .unwrap()
        .trim_end_matches('"')
        .to_owned()
}

#[test]
fn init_adds_a_second_workspace_after_writing_the_format() {
    let w = world(false);
    assert!(!w.home.join("format.json").exists());
    let before = fs::read_to_string(w.home.join("config.toml")).unwrap();
    let out = w.run(
        &w.elsewhere,
        &["init", "--workspace", w.beta.to_str().unwrap()],
    );
    assert!(out.status.success(), "{}", text(&out.stderr));
    let said = text(&out.stdout);
    assert!(said.contains("format.json"), "{said}");
    assert!(said.contains("2 workspaces"), "{said}");
    assert!(said.contains(w.alpha.to_str().unwrap()), "{said}");
    assert!(said.contains(w.beta.to_str().unwrap()), "{said}");
    let format = fs::read_to_string(w.home.join("format.json")).unwrap();
    assert!(format.contains("\"format\":2"), "{format}");
    let after = fs::read_to_string(w.home.join("config.toml")).unwrap();
    assert!(after.starts_with(&before), "{after}");
    assert!(
        after.contains(&format!("[[workspaces]]\npath = \"{}\"", w.beta.display())),
        "{after}"
    );
    let in_alpha = w.run(&w.alpha, &["brief", "--task", "x"]);
    assert!(text(&in_alpha.stdout).contains("ALPHA"));
    let in_beta = w.run(&w.beta, &["brief", "--task", "x"]);
    assert!(text(&in_beta.stdout).contains("BETA"));
    let why = w.refusal(&w.elsewhere, &["brief", "--task", "x"]);
    w.assert_lists_both_and_names_the_flag(&why);

    let again = w.run(
        &w.elsewhere,
        &["init", "--workspace", w.beta.to_str().unwrap()],
    );
    assert!(again.status.success(), "{}", text(&again.stderr));
    assert_eq!(
        fs::read_to_string(w.home.join("config.toml")).unwrap(),
        after
    );
}

#[test]
fn init_refuses_a_second_clone_of_a_notes_folder_with_the_same_id() {
    let w = world(false);
    let clone = w.alpha.parent().unwrap().join("alpha-clone");
    fs::create_dir_all(clone.join(".cyber")).unwrap();
    fs::copy(
        w.alpha.join(".cyber/cyber.toml"),
        clone.join(".cyber/cyber.toml"),
    )
    .unwrap();
    let why = w.refusal(
        &w.elsewhere,
        &["init", "--workspace", clone.to_str().unwrap()],
    );
    assert!(why.contains("share workspace_id"), "{why}");
    assert!(!fs::read_to_string(w.home.join("config.toml"))
        .unwrap()
        .contains("[[workspaces]]"));
}

#[test]
fn init_force_re_initialises_one_workspace_and_leaves_the_rest_in_place() {
    let w = world(true);
    let config = format!(
        "# my notes\nworkspace = \"{}\"\ningest_interval_minutes = 17\n\n[[workspaces]]\npath = \"{}\"\n",
        w.alpha.display(),
        w.beta.display()
    );
    fs::write(w.home.join("config.toml"), &config).unwrap();
    let alpha_toml = fs::read(w.alpha.join(".cyber/cyber.toml")).unwrap();
    let beta_id = workspace_id(&w.beta);
    let original = fs::read_to_string(w.beta.join(".cyber/cyber.toml")).unwrap();
    fs::write(
        w.beta.join(".cyber/cyber.toml"),
        original.replace("START HERE", "OLD ENTRY"),
    )
    .unwrap();
    let out = w.run(
        &w.elsewhere,
        &[
            "init",
            "--workspace",
            w.beta.to_str().unwrap(),
            "--notes-dir",
            "brain",
            "--entry-note",
            "brain/START HERE.md",
            "--force",
        ],
    );
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(
        fs::read_to_string(w.home.join("config.toml")).unwrap(),
        config
    );
    assert_eq!(
        fs::read(w.alpha.join(".cyber/cyber.toml")).unwrap(),
        alpha_toml
    );
    assert_eq!(
        fs::read_to_string(w.beta.join(".cyber/cyber.toml")).unwrap(),
        original
    );
    assert_eq!(workspace_id(&w.beta), beta_id);
}
