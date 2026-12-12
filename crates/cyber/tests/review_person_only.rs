use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const CYBER: &str = env!("CARGO_BIN_EXE_cyber");
const RECEIPT: &str = "01JCA5ZB3K9V7Q2M4N6P8R0T1W";

struct World {
    home: tempfile::TempDir,
    _dir: tempfile::TempDir,
    user: tempfile::TempDir,
    workspace: PathBuf,
}

impl World {
    fn new() -> World {
        let dir = tempfile::tempdir().unwrap();
        let workspace = fs::canonicalize(dir.path()).unwrap();
        fs::create_dir(workspace.join("notes")).unwrap();
        fs::write(workspace.join("notes/START HERE.md"), "# Start here\n").unwrap();
        let world = World {
            home: tempfile::tempdir().unwrap(),
            _dir: dir,
            user: tempfile::tempdir().unwrap(),
            workspace,
        };
        let root = world.workspace.display().to_string();
        let out = world.run(
            &[
                "init",
                "--workspace",
                &root,
                "--notes-dir",
                "notes",
                "--entry-note",
                "notes/START HERE.md",
            ],
            None,
        );
        assert!(out.status.success(), "{}", err(&out));
        let receipts = world.workspace.join(".cyber/receipts");
        fs::create_dir_all(&receipts).unwrap();
        let receipt = serde_json::json!({
            "protocol": "CYBER_V1", "id": RECEIPT,
            "proposal": "01JCA5ZB3K9V7Q2M4N6P8R0T1X",
            "proposal_hash": "a", "before_hash": "b", "after_hash": "c",
            "reviewer": "r", "invocation": "i", "verdict": "confirm", "notes": "",
            "at": "2026-11-09T00:35:00Z", "applied": "2026-11-09T00:35:01Z",
            "snapshot": null,
        });
        fs::write(
            receipts.join(format!("{RECEIPT}.json")),
            receipt.to_string(),
        )
        .unwrap();
        world
    }

    fn run(&self, args: &[&str], marker: Option<&str>) -> Output {
        let mut cmd = Command::new(CYBER);
        for (name, _) in cyber_core::accept::AGENT_MARKERS {
            cmd.env_remove(name);
        }
        if let Some(m) = marker {
            cmd.env(m, "1");
        }
        cmd.args(args)
            .env("CYBER_HOME", self.home.path())
            .env("HOME", self.user.path())
            .env_remove("CODEX_HOME")
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("RUST_LOG")
            .current_dir(&self.workspace)
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    fn reviews(&self) -> PathBuf {
        self.workspace.join(".cyber/reviews")
    }

    fn nothing_written(&self) {
        let reviews = self.reviews();
        let written: Vec<_> = fs::read_dir(&reviews)
            .map(|d| d.flatten().map(|e| e.path()).collect())
            .unwrap_or_default();
        assert!(written.is_empty(), "wrote {written:?}");
        assert!(!Path::new(&reviews).join(format!("{RECEIPT}.json")).exists());
    }
}

fn err(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn ok_is_refused_under_each_agent_marker_and_writes_nothing() {
    let world = World::new();
    for (marker, _) in cyber_core::accept::AGENT_MARKERS {
        let out = world.run(&["review", "--ok", RECEIPT], Some(marker));
        assert_eq!(out.status.code(), Some(1), "{marker}: {}", err(&out));
        assert!(out.stdout.is_empty(), "{marker}");
        let said = err(&out);
        assert!(
            said.contains("cyber review --ok is for the person, not an agent")
                && said.contains(&format!("{marker} is set")),
            "{marker}: {said}"
        );
        world.nothing_written();
    }
}

#[test]
fn ok_is_refused_without_a_terminal_and_writes_nothing() {
    let world = World::new();
    let out = world.run(&["review", "--ok", RECEIPT], None);
    assert_eq!(out.status.code(), Some(1), "{}", err(&out));
    assert!(out.stdout.is_empty());
    assert!(
        err(&out).contains("cyber review --ok asks a question and needs a terminal"),
        "{}",
        err(&out)
    );
    world.nothing_written();
}
