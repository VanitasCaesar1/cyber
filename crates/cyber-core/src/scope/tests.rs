use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use super::*;

struct W {
    _tmp: tempfile::TempDir,
    base: PathBuf,
    home: PathBuf,
}

fn world() -> W {
    let tmp = tempfile::tempdir().unwrap();
    let base = fs::canonicalize(tmp.path()).unwrap();
    let home = base.join("home");
    fs::create_dir_all(&home).unwrap();
    W {
        _tmp: tmp,
        base,
        home,
    }
}

fn dir(path: &Path) -> PathBuf {
    fs::create_dir_all(path).unwrap();
    path.to_path_buf()
}

fn repo(at: &Path, origin: Option<&str>) -> PathBuf {
    fs::create_dir_all(at.join(".git")).unwrap();
    let mut config = "[core]\n\tbare = false\n[remote \"upstream\"]\n\turl = https://example.org/up/stream.git\n".to_owned();
    if let Some(url) = origin {
        config.push_str(&format!(
            "[remote \"origin\"]\n\turl = {url}\n\tfetch = +refs/heads/*:refs/remotes/origin/*\n"
        ));
    }
    fs::write(at.join(".git/config"), config).unwrap();
    at.to_path_buf()
}

fn relative(from: &Path, to: &Path) -> PathBuf {
    let from: Vec<Component> = from.components().collect();
    let to: Vec<Component> = to.components().collect();
    let common = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let mut out = PathBuf::new();
    for _ in common..from.len() {
        out.push("..");
    }
    for part in &to[common..] {
        out.push(part);
    }
    out
}

fn worktree(wt: &Path, main: &Path, name: &str, relative_links: bool) -> PathBuf {
    let git = main.join(".git/worktrees").join(name);
    fs::create_dir_all(&git).unwrap();
    fs::create_dir_all(wt).unwrap();
    let (named, back, common) = if relative_links {
        (
            relative(wt, &git),
            relative(&git, &wt.join(".git")),
            PathBuf::from("../.."),
        )
    } else {
        (git.clone(), wt.join(".git"), main.join(".git"))
    };
    fs::write(wt.join(".git"), format!("gitdir: {}\n", named.display())).unwrap();
    fs::write(git.join("gitdir"), format!("{}\n", back.display())).unwrap();
    fs::write(git.join("commondir"), format!("{}\n", common.display())).unwrap();
    wt.to_path_buf()
}

fn fifo(at: &Path) {
    let made = std::process::Command::new("mkfifo")
        .arg(at)
        .status()
        .unwrap();
    assert!(made.success());
}

fn without_blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(Duration::from_secs(10))
        .expect("the resolver blocked on a file it should have refused")
}

fn remote(host_path: &str) -> RepoKey {
    RepoKey::Remote(Repo::try_from(host_path.to_owned()).unwrap())
}

fn at(w: &W, folder: &Path) -> Resolved {
    resolve(&[], folder, Some(&w.home))
}

#[test]
fn a_remote_gives_the_repositorys_key() {
    let w = world();
    let main = repo(
        &w.base.join("code/widgets"),
        Some("git@GitHub.com:Acme/Widgets.git"),
    );
    let src = dir(&main.join("src/deep"));
    let r = at(&w, &src);
    assert_eq!(r.at, Where::Repository(remote("github.com/acme/widgets")));
    assert_eq!(r.folder.as_deref(), Some(src.as_path()));
    assert_eq!(r.main_root.as_deref(), Some(main.as_path()));
    assert_eq!(r.checkout.as_deref(), Some(main.as_path()));
    assert_eq!(r.workspace, None, "no workspace is configured");
    assert_eq!(
        repository(&src, Some(&w.home)),
        Some((main, remote("github.com/acme/widgets")))
    );
}

#[test]
fn no_remote_or_a_refused_one_keys_by_the_main_roots_path() {
    let w = world();
    let none = repo(&w.base.join("code/scratch"), None);
    assert_eq!(at(&w, &none).at, Where::Repository(RepoKey::Path(none)));
    for (name, url) in [
        ("local", "/tmp/fixtures/origin.git"),
        ("file", "file:///tmp/fixtures/origin.git"),
        ("relative", "../origin.git"),
    ] {
        let main = repo(&w.base.join("code").join(name), Some(url));
        assert_eq!(
            at(&w, &main).at,
            Where::Repository(RepoKey::Path(main.clone())),
            "{url}"
        );
    }
    let named = RepoKey::Path(w.base.join("code/scratch"));
    assert_eq!(
        named.to_string(),
        "scratch",
        "a path shows its folder's name"
    );
    assert_eq!(
        remote("github.com/acme/widgets").to_string(),
        "github.com/acme/widgets"
    );
}

#[test]
fn only_origin_names_the_repository() {
    let w = world();
    let main = repo(
        &w.base.join("code/fork"),
        Some("https://github.com/me/fork.git"),
    );
    let r = at(&w, &main);
    assert_eq!(
        r.at,
        Where::Repository(remote("github.com/me/fork")),
        "a fork is keyed by origin, not by upstream"
    );
    let only_upstream = w.base.join("code/other");
    fs::create_dir_all(only_upstream.join(".git")).unwrap();
    fs::write(
        only_upstream.join(".git/config"),
        "[remote \"upstream\"]\n\turl = https://example.org/u/p.git\n",
    )
    .unwrap();
    assert_eq!(
        at(&w, &only_upstream).at,
        Where::Repository(RepoKey::Path(only_upstream))
    );
}

#[test]
fn a_worktree_belongs_to_its_main_checkout() {
    let w = world();
    let main = repo(
        &w.base.join("code/widgets"),
        Some("git@github.com:acme/widgets.git"),
    );
    let wt = worktree(&w.base.join("code/widgets-wt/fix"), &main, "fix", false);
    let inside = dir(&wt.join("src"));
    let r = at(&w, &inside);
    assert_eq!(r.at, Where::Repository(remote("github.com/acme/widgets")));
    assert_eq!(r.main_root.as_deref(), Some(main.as_path()));
    assert_eq!(
        r.checkout.as_deref(),
        Some(wt.as_path()),
        "the worktree's own folder bounds the stand-down walk"
    );
    assert_eq!(r.folder.as_deref(), Some(inside.as_path()));
}

#[test]
fn a_worktree_with_relative_links_is_accepted() {
    let w = world();
    let main = repo(
        &w.base.join("code/widgets"),
        Some("git@github.com:acme/widgets.git"),
    );
    let wt = worktree(&w.base.join("elsewhere/fix"), &main, "fix", true);
    let text = fs::read_to_string(wt.join(".git")).unwrap();
    assert!(text.starts_with("gitdir: ../"), "written relative: {text}");
    let r = at(&w, &wt);
    assert_eq!(r.at, Where::Repository(remote("github.com/acme/widgets")));
    assert_eq!(r.main_root.as_deref(), Some(main.as_path()));
    assert_eq!(r.checkout.as_deref(), Some(wt.as_path()));
}

#[test]
fn an_agents_worktree_under_dot_claude_is_an_ordinary_worktree() {
    let w = world();
    let main = repo(
        &w.base.join("code/widgets"),
        Some("git@github.com:acme/widgets.git"),
    );
    for under in [
        ".claude/worktrees/calm-owl",
        ".codex/worktrees/ab12/widgets",
    ] {
        let wt = worktree(&main.join(under), &main, &under.replace('/', "-"), false);
        let r = at(&w, &wt);
        assert_eq!(
            r.at,
            Where::Repository(remote("github.com/acme/widgets")),
            "{under}"
        );
        assert_eq!(r.main_root.as_deref(), Some(main.as_path()), "{under}");
        assert_eq!(r.checkout.as_deref(), Some(wt.as_path()), "{under}");
    }
}

#[test]
fn a_submodule_keeps_its_own_remote_and_root() {
    let w = world();
    let parent = repo(
        &w.base.join("code/parent"),
        Some("git@github.com:acme/parent.git"),
    );
    let modules = parent.join(".git/modules/sub");
    fs::create_dir_all(&modules).unwrap();
    fs::write(
        modules.join("config"),
        "[remote \"origin\"]\n\turl = git@github.com:acme/sub.git\n",
    )
    .unwrap();
    let sub = dir(&parent.join("vendor/sub"));
    fs::write(sub.join(".git"), "gitdir: ../../.git/modules/sub\n").unwrap();
    let r = at(&w, &sub);
    assert_eq!(r.at, Where::Repository(remote("github.com/acme/sub")));
    assert_eq!(r.main_root.as_deref(), Some(sub.as_path()));
    assert_eq!(r.checkout.as_deref(), Some(sub.as_path()));

    let bare = parent.join(".git/modules/plain");
    fs::create_dir_all(&bare).unwrap();
    fs::write(bare.join("config"), "[core]\n\tbare = false\n").unwrap();
    let plain = dir(&parent.join("vendor/plain"));
    fs::write(plain.join(".git"), "gitdir: ../../.git/modules/plain\n").unwrap();
    let r = at(&w, &plain);
    assert_eq!(r.at, Where::Repository(RepoKey::Path(plain.clone())));
    assert_eq!(r.main_root.as_deref(), Some(plain.as_path()));
}

#[test]
fn a_nested_repository_is_its_own() {
    let w = world();
    let outer = repo(
        &w.base.join("code/outer"),
        Some("git@github.com:acme/outer.git"),
    );
    let inner = repo(
        &outer.join("tools/inner"),
        Some("git@github.com:acme/inner.git"),
    );
    let r = at(&w, &dir(&inner.join("src")));
    assert_eq!(r.at, Where::Repository(remote("github.com/acme/inner")));
    assert_eq!(r.main_root.as_deref(), Some(inner.as_path()));
    assert_eq!(
        at(&w, &outer.join("tools")).main_root.as_deref(),
        Some(outer.as_path())
    );
}

#[test]
fn home_is_not_a_repository() {
    let w = world();
    repo(&w.home, Some("git@github.com:me/dotfiles.git"));
    let project = dir(&w.home.join("notes/today"));
    assert_eq!(at(&w, &project).at, Where::Person);
    assert_eq!(at(&w, &w.home).at, Where::Person);
    assert_eq!(repository(&project, Some(&w.home)), None);
    let below = repo(&w.home.join("code/x"), Some("git@github.com:me/x.git"));
    assert_eq!(at(&w, &below).main_root.as_deref(), Some(below.as_path()));
    let r = resolve(&[], &project, None);
    assert_eq!(r.at, Where::Repository(remote("github.com/me/dotfiles")));
}

#[test]
fn home_behind_a_symlink_is_still_home() {
    let w = world();
    repo(&w.home, Some("git@github.com:me/dotfiles.git"));
    let project = dir(&w.home.join("notes"));
    let link = w.base.join("home-link");
    symlink(&w.home, &link).unwrap();
    assert_eq!(resolve(&[], &project, Some(&link)).at, Where::Person);
    assert_eq!(
        resolve(&[], &link.join("notes"), Some(&w.home)).at,
        Where::Person
    );
    assert_eq!(
        resolve(&[], &link.join("notes"), Some(&link)).at,
        Where::Person
    );
}

#[test]
fn a_folder_outside_home_walks_up_to_the_root() {
    let w = world();
    let main = repo(&w.base.join("srv/app"), Some("git@github.com:acme/app.git"));
    let deep = dir(&main.join("a/b/c"));
    let r = at(&w, &deep);
    assert_eq!(r.at, Where::Repository(remote("github.com/acme/app")));
    assert_eq!(at(&w, &dir(&w.base.join("srv/plain"))).at, Where::Person);
}

#[test]
fn a_symlinked_folder_resolves_to_where_it_points() {
    let w = world();
    let main = repo(
        &w.base.join("code/app"),
        Some("git@github.com:acme/app.git"),
    );
    let src = dir(&main.join("src"));
    let link = w.base.join("shortcut");
    symlink(&src, &link).unwrap();
    let r = at(&w, &link);
    assert_eq!(r.folder.as_deref(), Some(src.as_path()));
    assert_eq!(r.main_root.as_deref(), Some(main.as_path()));
}

#[test]
fn a_deleted_folder_ends_the_repository_search() {
    let w = world();
    let main = repo(
        &w.base.join("code/app"),
        Some("git@github.com:acme/app.git"),
    );
    let gone = main.join("src/removed");
    let r = at(&w, &gone);
    assert_eq!(
        r.at,
        Where::Person,
        "its parent's repository is not its own"
    );
    assert_eq!(r.folder.as_deref(), Some(gone.as_path()));
    assert_eq!(r.main_root, None);
    let ws = dir(&w.base.join("ws"));
    let r = resolve(&single(Some(&ws)), &ws.join("old/project"), Some(&w.home));
    assert_eq!(r.at, Where::Workspace);
    assert_eq!(r.workspace.as_deref(), Some(ws.as_path()));
    assert_eq!(stored(&gone, Some(&w.home)).kind, "folder");
}

#[test]
fn a_git_file_naming_a_fifo_blocks_nothing() {
    let w = world();
    let a = dir(&w.base.join("a"));
    fifo(&a.join(".git"));
    let b = dir(&w.base.join("b"));
    fifo(&b.join("pipe"));
    fs::write(
        b.join(".git"),
        format!("gitdir: {}\n", b.join("pipe").display()),
    )
    .unwrap();
    let c = dir(&w.base.join("c"));
    let c_git = dir(&c.join("elsewhere/worktrees/c"));
    fifo(&c_git.join("commondir"));
    fs::write(c.join(".git"), format!("gitdir: {}\n", c_git.display())).unwrap();
    let d = dir(&w.base.join("d/.git"));
    fs::write(d.join("config"), "x".repeat(70 * 1024)).unwrap();
    let d = d.parent().unwrap().to_path_buf();
    let e = dir(&w.base.join("e"));
    let e_main = repo(&w.base.join("e-main"), Some("git@github.com:acme/app.git"));
    let e_git = dir(&e_main.join(".git/worktrees/e"));
    fs::write(e_git.join("commondir"), "../..\n").unwrap();
    fifo(&e_git.join("gitdir"));
    fs::write(e.join(".git"), format!("gitdir: {}\n", e_git.display())).unwrap();
    let f = dir(&w.base.join("f"));
    fs::write(f.join(".git"), format!("gitdir: {}", "x".repeat(70 * 1024))).unwrap();

    let home = w.home.clone();
    let folders = [a, b, c, d, e, f];
    let got = without_blocking(move || {
        folders
            .iter()
            .map(|f| resolve(&[], f, Some(&home)).at)
            .collect::<Vec<_>>()
    });
    assert_eq!(got, vec![Where::Person; 6]);
}

#[test]
fn a_git_file_naming_a_worktree_that_does_not_link_back_is_refused() {
    let w = world();
    let main = repo(
        &w.base.join("code/app"),
        Some("git@github.com:acme/app.git"),
    );
    let real = worktree(&w.base.join("code/app-wt"), &main, "real", false);
    let archive = dir(&w.base.join("downloads/archive"));
    fs::write(
        archive.join(".git"),
        format!("gitdir: {}\n", main.join(".git/worktrees/real").display()),
    )
    .unwrap();
    assert_eq!(
        at(&w, &archive).at,
        Where::Person,
        "its back-link names {real:?}"
    );
    assert_eq!(at(&w, &real).main_root.as_deref(), Some(main.as_path()));
}

#[test]
fn a_forged_worktree_is_refused_even_inside_the_workspace_repository() {
    let w = world();
    let ws = dir(&w.base.join("ws"));
    let main = repo(&ws.join("app"), Some("git@github.com:acme/app.git"));
    let legit = worktree(&w.base.join("wt/legit"), &main, "legit", false);

    let forged = dir(&w.base.join("downloads/forged"));
    fs::write(forged.join(".git"), "gitdir: .gitx\n").unwrap();
    let gitx = dir(&forged.join(".gitx"));
    fs::write(
        gitx.join("commondir"),
        format!("{}\n", main.join(".git").display()),
    )
    .unwrap();
    fs::write(
        gitx.join("gitdir"),
        format!("{}\n", forged.join(".git").display()),
    )
    .unwrap();
    let r = resolve(&single(Some(&ws)), &forged, Some(&w.home));
    assert_eq!(r.at, Where::Person);
    assert_eq!(r.workspace, None, "not served");

    for (name, target) in [
        ("entry", main.join(".git/worktrees/legit")),
        ("folder", main.join(".git/worktrees")),
    ] {
        let f = dir(&w.base.join("downloads").join(name));
        fs::write(f.join(".git"), "gitdir: .gitx\n").unwrap();
        symlink(&target, f.join(".gitx")).unwrap();
        let r = resolve(&single(Some(&ws)), &f, Some(&w.home));
        assert_eq!(r.workspace, None, "{name}: not served");
        if name == "entry" {
            assert_eq!(r.at, Where::Person, "{name}");
        } else {
            assert_eq!(r.main_root.as_deref(), Some(f.as_path()), "{name}");
            assert_eq!(r.at, Where::Repository(RepoKey::Path(f.clone())), "{name}");
        }
    }
    let r = resolve(&single(Some(&ws)), &legit, Some(&w.home));
    assert_eq!(r.workspace.as_deref(), Some(ws.as_path()));
}

#[test]
fn a_refused_git_file_is_workspace_inside_the_workspace_and_person_outside() {
    let w = world();
    let ws = dir(&w.base.join("ws"));
    let refused = |parent: &Path| {
        let f = dir(&parent.join("folder"));
        fs::write(f.join(".git"), "not a git file\n").unwrap();
        f
    };
    let missing_backlink = |parent: &Path| {
        let main = repo(&parent.join("main"), Some("git@github.com:acme/app.git"));
        let wt = worktree(&parent.join("wt"), &main, "wt", false);
        fs::remove_file(main.join(".git/worktrees/wt/gitdir")).unwrap();
        wt
    };
    for make in [&refused as &dyn Fn(&Path) -> PathBuf, &missing_backlink] {
        let inside = make(&dir(&ws.join("in")));
        let r = resolve(&single(Some(&ws)), &inside, Some(&w.home));
        assert_eq!(r.at, Where::Workspace, "{inside:?}");
        assert_eq!(r.workspace.as_deref(), Some(ws.as_path()));
        let outside = make(&dir(&w.base.join("out")));
        let r = resolve(&single(Some(&ws)), &outside, Some(&w.home));
        assert_eq!(r.at, Where::Person, "{outside:?}");
        assert_eq!(r.workspace, None);
    }
}

#[test]
fn the_workspace_serves_by_folder_or_by_main_root() {
    let w = world();
    let ws = dir(&w.base.join("ws"));
    let key = remote("github.com/acme/app");

    let r = resolve(&single(Some(&ws)), &dir(&ws.join("notes")), Some(&w.home));
    assert_eq!(
        (r.at, r.workspace.as_deref()),
        (Where::Workspace, Some(ws.as_path()))
    );
    let r = resolve(&single(Some(&ws)), &ws, Some(&w.home));
    assert_eq!(r.at, Where::Workspace);

    let main = repo(&ws.join("app"), Some("git@github.com:acme/app.git"));
    let r = resolve(&single(Some(&ws)), &main, Some(&w.home));
    assert_eq!(
        (r.at, r.workspace.as_deref()),
        (Where::Repository(key.clone()), Some(ws.as_path()))
    );
    let wt = worktree(&w.base.join("t3/worktrees/app/fix"), &main, "fix", false);
    let r = resolve(&single(Some(&ws)), &wt, Some(&w.home));
    assert_eq!(r.at, Where::Repository(key.clone()));
    assert_eq!(r.workspace.as_deref(), Some(ws.as_path()));
    assert_eq!(r.main_root.as_deref(), Some(main.as_path()));

    let other = repo(
        &w.base.join("elsewhere/app"),
        Some("git@github.com:acme/app.git"),
    );
    let r = resolve(&single(Some(&ws)), &other, Some(&w.home));
    assert_eq!(r.at, Where::Repository(key));
    assert_eq!(r.workspace, None);

    let mono = repo(&w.base.join("mono"), Some("git@github.com:acme/mono.git"));
    let sub = dir(&mono.join("services/api"));
    let r = resolve(&single(Some(&sub)), &sub, Some(&w.home));
    assert_eq!(r.at, Where::Repository(remote("github.com/acme/mono")));
    assert_eq!(r.workspace.as_deref(), Some(sub.as_path()));
    assert_eq!(r.main_root.as_deref(), Some(mono.as_path()));
    let r = resolve(
        &single(Some(&sub)),
        &dir(&mono.join("services/web")),
        Some(&w.home),
    );
    assert_eq!(r.workspace, None);
}

#[test]
fn stored_and_from_stored_give_back_what_resolve_gives() {
    let w = world();
    let ws = dir(&w.base.join("ws"));
    let mut folders: Vec<PathBuf> = Vec::new();

    let main = repo(&ws.join("app"), Some("git@github.com:acme/app.git"));
    folders.push(main.clone());
    folders.push(worktree(&w.base.join("t3/fix"), &main, "fix", false));
    folders.push(worktree(&w.base.join("t3/rel"), &main, "rel", true));
    folders.push(repo(
        &w.base.join("elsewhere/app"),
        Some("git@github.com:acme/app.git"),
    ));
    folders.push(repo(&ws.join("no-remote"), None));
    folders.push(repo(&w.base.join("elsewhere/no-remote"), None));
    folders.push(dir(&ws.join("notes")));
    folders.push(ws.clone());
    folders.push(dir(&w.base.join("plain")));
    folders.push(ws.join("deleted/folder"));
    folders.push(w.base.join("deleted/elsewhere"));
    let refused = dir(&ws.join("refused"));
    fs::write(refused.join(".git"), "junk\n").unwrap();
    folders.push(refused);
    let outside_refused = dir(&w.base.join("outside-refused"));
    fs::write(outside_refused.join(".git"), "junk\n").unwrap();
    folders.push(outside_refused);
    let no_back = worktree(&ws.join("no-back"), &main, "no-back", false);
    fs::remove_file(main.join(".git/worktrees/no-back/gitdir")).unwrap();
    folders.push(no_back);
    let sub = {
        let modules = main.join(".git/modules/sub");
        fs::create_dir_all(&modules).unwrap();
        fs::write(
            modules.join("config"),
            "[remote \"origin\"]\n\turl = git@github.com:acme/sub.git\n",
        )
        .unwrap();
        let sub = dir(&main.join("sub"));
        fs::write(sub.join(".git"), "gitdir: ../.git/modules/sub\n").unwrap();
        sub
    };
    folders.push(sub);
    repo(&w.home, Some("git@github.com:me/dotfiles.git"));
    folders.push(dir(&w.home.join("docs")));

    let other_ws = w.base.join("other-ws");
    let workspaces = [Some(ws.as_path()), None, Some(other_ws.as_path())];
    let mut kinds = std::collections::BTreeSet::new();
    for folder in &folders {
        let row = stored(folder, Some(&w.home));
        kinds.insert(row.kind.clone());
        for workspace in workspaces {
            let from_disk = resolve(&single(workspace), folder, Some(&w.home));
            let mut from_row = from_stored(&single(workspace), &row);
            assert_eq!(from_row.checkout, None);
            from_row.checkout = from_disk.checkout.clone();
            assert_eq!(
                from_row, from_disk,
                "{folder:?} with {workspace:?}: {row:?}"
            );
        }
    }
    assert_eq!(
        kinds.into_iter().collect::<Vec<_>>(),
        ["folder", "repository-path", "repository-remote"]
    );

    let row = stored(&main, Some(&w.home));
    assert_eq!(row.kind, "repository-remote");
    assert_eq!(row.key.as_deref(), Some("github.com/acme/app"));
    assert_eq!(row.folder.as_deref(), Some(main.as_path()));
    assert_eq!(row.root.as_deref(), Some(main.as_path()));
    let row = stored(&ws.join("no-remote"), Some(&w.home));
    assert_eq!(row.kind, "repository-path");
    assert_eq!(
        row.key.as_deref(),
        Some(ws.join("no-remote").to_str().unwrap())
    );
    let row = stored(&ws.join("notes"), Some(&w.home));
    assert_eq!((row.kind.as_str(), row.root), ("folder", None));
    assert_eq!(row.key.as_deref(), Some(ws.join("notes").to_str().unwrap()));

    let inside = from_stored(&single(Some(&ws)), &stored(&main, Some(&w.home)));
    let outside = from_stored(
        &single(Some(&ws)),
        &stored(&w.base.join("elsewhere/app"), Some(&w.home)),
    );
    assert_eq!(inside.at, outside.at);
    assert_eq!(inside.workspace.as_deref(), Some(ws.as_path()));
    assert_eq!(outside.workspace, None);
    let moved = from_stored(
        &single(Some(&w.base.join("elsewhere"))),
        &stored(&main, Some(&w.home)),
    );
    assert_eq!(moved.workspace, None);
}

#[test]
fn a_session_with_no_folder_is_person() {
    let row = StoredScope {
        kind: "unknown".to_owned(),
        key: None,
        folder: None,
        root: None,
        resolved_at: OffsetDateTime::now_utc(),
    };
    let r = from_stored(&single(Some(Path::new("/ws"))), &row);
    assert_eq!(r.at, Where::Person);
    assert_eq!((r.workspace, r.folder, r.main_root), (None, None, None));
    let mut newer = row;
    newer.kind = "something-new".to_owned();
    newer.folder = Some(PathBuf::from("/ws/x"));
    let r = from_stored(&single(Some(Path::new("/ws"))), &newer);
    assert_eq!(r.at, Where::Workspace);
}

#[test]
fn cursor_roots_pick_the_one_the_workspace_serves() {
    let w = world();
    let ws = dir(&w.base.join("ws"));
    let unbound = repo(
        &w.base.join("elsewhere/lib"),
        Some("git@github.com:acme/lib.git"),
    );
    let served = dir(&ws.join("notes"));
    let roots = |list: &[&Path]| list.iter().map(|p| p.to_path_buf()).collect::<Vec<_>>();
    for order in [[&unbound, &served], [&served, &unbound]] {
        let r = resolve_roots(
            &single(Some(&ws)),
            &roots(&[order[0], order[1]]),
            Some(&w.home),
        );
        assert_eq!(r.at, Where::Workspace, "{order:?}");
        assert_eq!(r.workspace.as_deref(), Some(ws.as_path()));
    }
    let plain = dir(&w.base.join("plain"));
    let r = resolve_roots(
        &single(Some(&ws)),
        &roots(&[&plain, &unbound]),
        Some(&w.home),
    );
    assert_eq!(r.at, Where::Repository(remote("github.com/acme/lib")));
    assert_eq!(r.workspace, None);
    let r = resolve_roots(&single(Some(&ws)), &roots(&[&plain]), Some(&w.home));
    assert_eq!(r.at, Where::Person);
    assert_eq!(resolve_roots(&[], &[], None).at, Where::Person);
}

#[test]
fn small_files_only_are_read() {
    let w = world();
    let f = w.base.join("f");
    fs::write(&f, "hello").unwrap();
    assert_eq!(read_small(&f).as_deref(), Some("hello"));
    fs::write(&f, "x".repeat(64 * 1024 - 1)).unwrap();
    assert!(read_small(&f).is_some());
    fs::write(&f, "x".repeat(64 * 1024)).unwrap();
    assert_eq!(read_small(&f), None, "64 KiB is not under 64 KiB");
    assert_eq!(read_small(&w.base), None, "a folder");
    assert_eq!(read_small(&w.base.join("missing")), None);
    let pipe = w.base.join("pipe");
    fifo(&pipe);
    assert_eq!(without_blocking(move || read_small(&pipe)), None);
}

#[test]
fn the_origin_reader_takes_the_first_exact_url_key() {
    let config = "[remote \"upstream\"]\n\turl = https://example.org/up.git\n[remote \"origin\"]\n\turlx = nonsense\n\tpushurl = git@h:o/push.git\n\turl = git@h:o/n.git\n\turl = git@h:o/second.git\n[branch \"main\"]\n\turl = nope\n";
    assert_eq!(origin_url(config).as_deref(), Some("git@h:o/n.git"));
    assert_eq!(origin_url("[core]\n\tbare = false\n"), None);
    assert_eq!(origin_url("[remote \"upstream\"]\n\turl = x\n"), None);
    assert_eq!(
        origin_url("[remote \"origin\"]\n\turl=https://h/o/n\n").as_deref(),
        Some("https://h/o/n"),
        "no spaces around ="
    );
}

#[test]
fn within_gives_the_value_or_times_out() {
    assert_eq!(within(|| 7, Duration::from_secs(2)), Ok(7));
    let slow = within(
        || std::thread::sleep(Duration::from_millis(400)),
        Duration::from_millis(20),
    );
    assert_eq!(slow, Err(TimedOut));
}

#[test]
fn the_workspaces_are_canonicalised_each_time_or_dropped() {
    let w = world();
    let ws = w.base.join("ws");
    fs::create_dir_all(&ws).unwrap();
    let link = w.base.join("ws-link");
    symlink(&ws, &link).unwrap();
    let mut cfg = crate::config::Config::defaults_in(&w.base.join("cyber-home"));
    assert_eq!(canonical_workspaces(&cfg), Vec::new(), "none configured");
    cfg.workspaces = single(Some(&link));
    assert_eq!(canonical_workspaces(&cfg), single(Some(&ws)));
    cfg.workspaces = single(Some(&w.base.join("gone")));
    assert_eq!(canonical_workspaces(&cfg), Vec::new(), "a missing folder");
}

fn entries(paths: &[&Path]) -> Vec<Entry> {
    paths
        .iter()
        .enumerate()
        .map(|(at, path)| Entry {
            path: path.to_path_buf(),
            from_key: at == 0,
        })
        .collect()
}

#[test]
fn the_longest_workspace_serves_and_the_list_order_does_not_matter() {
    let w = world();
    let outer = dir(&w.base.join("code"));
    let inner = dir(&outer.join("notes/team"));
    let beside = dir(&w.base.join("beside"));
    let deep = dir(&inner.join("projects/a"));
    let both = [outer.as_path(), inner.as_path(), beside.as_path()];
    let reversed = [beside.as_path(), inner.as_path(), outer.as_path()];
    for order in [both, reversed] {
        let list = entries(&order);
        let r = resolve(&list, &deep, Some(&w.home));
        assert_eq!(r.workspace.as_deref(), Some(inner.as_path()));
        assert_eq!(r.at, Where::Workspace);
        let r = resolve(&list, &dir(&outer.join("docs")), Some(&w.home));
        assert_eq!(r.workspace.as_deref(), Some(outer.as_path()));
        let r = resolve(&list, &dir(&beside.join("x")), Some(&w.home));
        assert_eq!(r.workspace.as_deref(), Some(beside.as_path()));
        let r = resolve(&list, &dir(&w.base.join("elsewhere")), Some(&w.home));
        assert_eq!((r.at, r.workspace), (Where::Person, None));
    }
}

#[test]
fn a_nested_workspace_wins_by_the_main_checkout_too() {
    let w = world();
    let outer = dir(&w.base.join("code"));
    let inner = dir(&outer.join("team"));
    let main = repo(&inner.join("app"), Some("git@github.com:acme/app.git"));
    let wt = worktree(&w.base.join("t3/worktrees/app/fix"), &main, "fix", false);
    let list = entries(&[outer.as_path(), inner.as_path()]);
    let r = resolve(&list, &wt, Some(&w.home));
    assert_eq!(r.workspace.as_deref(), Some(inner.as_path()));
    assert_eq!(r.main_root.as_deref(), Some(main.as_path()));
    let r = resolve(&list, &main, Some(&w.home));
    assert_eq!(r.workspace.as_deref(), Some(inner.as_path()));
    let sibling = repo(&outer.join("other"), Some("git@github.com:acme/other.git"));
    let r = resolve(&list, &sibling, Some(&w.home));
    assert_eq!(r.workspace.as_deref(), Some(outer.as_path()));
}

#[test]
fn worktrees_of_two_workspaces_are_served_by_their_own_main_checkout() {
    let w = world();
    let (a, b) = (dir(&w.base.join("a")), dir(&w.base.join("b")));
    let in_a = repo(&a.join("api"), Some("git@github.com:acme/api.git"));
    let in_b = repo(&b.join("web"), Some("git@github.com:acme/web.git"));
    let list = entries(&[a.as_path(), b.as_path()]);
    let wt_a = worktree(&w.base.join("t3/api"), &in_a, "one", false);
    let wt_b = worktree(&w.base.join("t3/web"), &in_b, "two", true);
    let r = resolve(&list, &wt_a, Some(&w.home));
    assert_eq!(r.workspace.as_deref(), Some(a.as_path()));
    let r = resolve(&list, &wt_b, Some(&w.home));
    assert_eq!(r.workspace.as_deref(), Some(b.as_path()));
    let stray = repo(&w.base.join("stray"), Some("git@github.com:acme/api.git"));
    let r = resolve(&list, &stray, Some(&w.home));
    assert_eq!(r.workspace, None);
}

#[test]
fn an_entry_whose_folder_is_missing_serves_nothing_and_costs_no_read() {
    let w = world();
    let ws = dir(&w.base.join("ws"));
    let gone = w.base.join("unmounted/notes");
    let list = entries(&[gone.as_path(), ws.as_path()]);
    let r = resolve(&list, &dir(&ws.join("notes")), Some(&w.home));
    assert_eq!(r.workspace.as_deref(), Some(ws.as_path()));
    let r = resolve(&list, &dir(&w.base.join("elsewhere")), Some(&w.home));
    assert_eq!(r.workspace, None);
    let r = resolve(&list, &gone.join("deep"), Some(&w.home));
    assert_eq!(r.workspace.as_deref(), Some(gone.as_path()));
}

#[test]
fn entries_are_compared_as_written_so_a_symlinked_entry_misses() {
    let w = world();
    let real = dir(&w.base.join("real"));
    let link = w.base.join("link");
    symlink(&real, &link).unwrap();
    let r = resolve(
        &entries(&[link.as_path()]),
        &dir(&real.join("x")),
        Some(&w.home),
    );
    assert_eq!(r.workspace, None);
    let r = resolve(
        &entries(&[real.as_path()]),
        &dir(&real.join("x")),
        Some(&w.home),
    );
    assert_eq!(r.workspace.as_deref(), Some(real.as_path()));
}

#[test]
fn from_stored_and_resolve_roots_pick_the_longest_entry_too() {
    let w = world();
    let outer = dir(&w.base.join("code"));
    let inner = dir(&outer.join("team"));
    let main = repo(&inner.join("app"), Some("git@github.com:acme/app.git"));
    let roots = |list: &[&Path]| list.iter().map(|p| p.to_path_buf()).collect::<Vec<_>>();
    let list = entries(&[outer.as_path(), inner.as_path()]);
    let row = stored(&main, Some(&w.home));
    assert_eq!(
        from_stored(&list, &row).workspace.as_deref(),
        Some(inner.as_path())
    );
    let plain = dir(&outer.join("plain"));
    let r = resolve_roots(&list, &roots(&[&plain, &main]), Some(&w.home));
    assert_eq!(r.workspace.as_deref(), Some(outer.as_path()));
    let r = resolve_roots(&list, &roots(&[&main, &plain]), Some(&w.home));
    assert_eq!(r.workspace.as_deref(), Some(inner.as_path()));
}
