use std::os::unix::fs::{symlink, MetadataExt as _, PermissionsExt as _};

use super::*;

const LOCK_FAST: Duration = Duration::from_millis(200);

fn home() -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir(home.path())).unwrap();
    home
}

fn proof_write(name: &str, text: &[u8]) -> PersonConfirmed {
    PersonConfirmed::for_test(Action::ChipWrite {
        name: name.to_owned(),
        after_sha256: digest(text),
    })
}

fn put(home: &Path, name: &str, text: &[u8], expected: &Expected) -> Result<Written, WriteError> {
    write(home, name, text, expected, proof_write(name, text))
}

fn disk(home: &Path, name: &str) -> Vec<u8> {
    fs::read(chip_path(home, name)).unwrap()
}

fn proof_undo(home: &Path, name: &str) -> PersonConfirmed {
    let view = undo_record(home, name).unwrap().unwrap();
    PersonConfirmed::for_test(Action::ChipUndo {
        name: name.to_owned(),
        record_sha256: view.record_sha256,
    })
}

fn undo_now(home: &Path, name: &str) -> Result<Undone, WriteError> {
    undo(home, name, proof_undo(home, name))
}

fn log_lines(home: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for e in fs::read_dir(crate::hook_log::logs_dir(home))
        .into_iter()
        .flatten()
    {
        let e = e.unwrap();
        if e.file_name().to_string_lossy().starts_with("person-") {
            out.extend(
                fs::read_to_string(e.path())
                    .unwrap()
                    .lines()
                    .map(str::to_owned),
            );
        }
    }
    out
}

#[test]
fn a_new_chip_then_a_replace_then_undo_twice() {
    let h = home();
    let w = put(h.path(), "craft", b"# Craft\none\n", &Expected::Absent).unwrap();
    assert_eq!(w.before, None);
    assert_eq!(w.after.bytes, 12);
    assert_eq!(w.undo, UndoStatus::Recorded);
    assert_eq!(disk(h.path(), "craft"), b"# Craft\none\n");
    let w = put(
        h.path(),
        "craft",
        b"# Craft\ntwo\n",
        &Expected::Bytes(b"# Craft\none\n".to_vec()),
    )
    .unwrap();
    assert_eq!(w.undo, UndoStatus::Recorded);
    let u = undo_now(h.path(), "craft").unwrap();
    assert!(!u.deleted);
    assert_eq!(disk(h.path(), "craft"), b"# Craft\none\n");
    assert!(undo_record(h.path(), "craft").unwrap().is_none());
    let again = undo(
        h.path(),
        "craft",
        PersonConfirmed::for_test(Action::ChipUndo {
            name: "craft".into(),
            record_sha256: "0".repeat(64),
        }),
    );
    assert_eq!(
        again.unwrap_err().to_string(),
        "cyber: nothing to undo for craft."
    );
}

#[test]
fn undo_of_a_new_chip_deletes_it() {
    let h = home();
    put(h.path(), "ops", b"# Ops\n", &Expected::Absent).unwrap();
    let u = undo_now(h.path(), "ops").unwrap();
    assert!(u.deleted);
    assert_eq!(u.after, None);
    assert!(!chip_path(h.path(), "ops").exists());
    assert!(undo_record(h.path(), "ops").unwrap().is_none());
}

#[test]
fn undo_refuses_after_a_later_edit_and_leaves_the_edit() {
    let h = home();
    put(h.path(), "craft", b"# one\n", &Expected::Absent).unwrap();
    put(
        h.path(),
        "craft",
        b"# two\n",
        &Expected::Bytes(b"# one\n".to_vec()),
    )
    .unwrap();
    let view = undo_record(h.path(), "craft").unwrap().unwrap();
    assert!(view.undoable);
    fs::write(chip_path(h.path(), "craft"), b"# edited elsewhere\n").unwrap();
    assert!(!undo_record(h.path(), "craft").unwrap().unwrap().undoable);
    let err = undo(
        h.path(),
        "craft",
        PersonConfirmed::for_test(Action::ChipUndo {
            name: "craft".into(),
            record_sha256: view.record_sha256,
        }),
    )
    .unwrap_err();
    assert_eq!(
        err.to_string(),
        "cyber: craft changed after cyber chip write; nothing undone."
    );
    assert_eq!(disk(h.path(), "craft"), b"# edited elsewhere\n");
}

#[test]
fn a_chip_over_the_cap_on_disk_is_read_whole_replaced_and_leaves_no_undo() {
    let h = home();
    let big = vec![b'x'; 9_120];
    fs::write(chip_path(h.path(), "craft"), &big).unwrap();
    let e = read_for_edit(h.path(), "craft").unwrap().unwrap();
    assert_eq!(e.bytes, big);
    assert!(!e.fits);
    assert_eq!(
        e.why_not_undoable("craft"),
        Some("the chip on disk is over the cap")
    );
    fs::create_dir_all(undo_dir(h.path())).unwrap();
    fs::write(record_path(h.path(), "craft"), b"{}").unwrap();
    let w = put(h.path(), "craft", b"# short\n", &Expected::Bytes(big)).unwrap();
    assert_eq!(
        w.undo,
        UndoStatus::Unavailable("the chip on disk is over the cap")
    );
    assert!(!record_path(h.path(), "craft").exists());
    assert!(undo_record(h.path(), "craft").unwrap().is_none());
    let huge = vec![b'y'; 70_112];
    fs::write(chip_path(h.path(), "huge"), &huge).unwrap();
    let err = read_for_edit(h.path(), "huge").unwrap_err();
    assert_eq!(
        err.to_string(),
        "cyber: huge is 70 112 bytes, too large to edit here; open $CYBER_HOME/chips/huge.md in an editor."
    );
    let err = put(h.path(), "huge", b"# ok\n", &Expected::Bytes(huge.clone())).unwrap_err();
    assert!(matches!(err, WriteError::TooLarge { bytes: 70_112, .. }));
    assert_eq!(disk(h.path(), "huge"), huge);
    fs::write(chip_path(h.path(), "edge"), vec![b'z'; 65_536]).unwrap();
    assert!(read_for_edit(h.path(), "edge").unwrap().is_some());
    fs::write(chip_path(h.path(), "edge"), vec![b'z'; 65_537]).unwrap();
    assert!(read_for_edit(h.path(), "edge").is_err());
}

#[test]
fn read_for_edit_says_absent_and_refuses_off_and_bad_names() {
    let h = home();
    assert_eq!(read_for_edit(h.path(), "nope").unwrap(), None);
    assert!(matches!(
        read_for_edit(h.path(), "../x"),
        Err(WriteError::BadName(_))
    ));
    let bare = tempfile::tempdir().unwrap();
    assert!(matches!(
        read_for_edit(bare.path(), "craft"),
        Err(WriteError::Off(_))
    ));
}

#[test]
fn the_cap_the_text_rules_and_the_unchanged_file() {
    let h = home();
    let at = vec![b'a'; 9_000];
    put(h.path(), "at", &at, &Expected::Absent).unwrap();
    assert_eq!(disk(h.path(), "at"), at);
    let over = vec![b'a'; 9_001];
    let err = put(h.path(), "over", &over, &Expected::Absent).unwrap_err();
    assert_eq!(
        err.to_string(),
        "cyber: over would be 9 001 bytes, over the 9 000-byte cap; nothing written."
    );
    assert!(!chip_path(h.path(), "over").exists());
    for (text, want) in [
        (&b""[..], "empty"),
        (&b" \n\t\n"[..], "empty"),
        (&[0xff, 0xfe, b'a'][..], "not UTF-8"),
    ] {
        let err = put(h.path(), "bad", text, &Expected::Absent).unwrap_err();
        assert!(err.to_string().contains(want), "{err}");
    }
    assert!(!chip_path(h.path(), "bad").exists());
    let err = put(h.path(), "at", &at, &Expected::Bytes(at.clone())).unwrap_err();
    assert_eq!(
        err.to_string(),
        "cyber: at already holds that text; nothing written."
    );
}

#[test]
fn control_and_direction_characters_are_refused_but_tab_and_crlf_are_kept() {
    let h = home();
    let err = put(h.path(), "c", b"a\nb\n\x1b[31mred\n", &Expected::Absent).unwrap_err();
    assert_eq!(
        err.to_string(),
        "cyber: c has a control character (U+001B) on line 3; nothing written."
    );
    for text in [
        "a\rb\n",
        "ab\u{202e}cd\n",
        "x\n\u{2066}y\n",
        "a\u{200b}b\n",
        "\u{feff}a\n",
        "a\r",
    ] {
        assert!(
            put(h.path(), "c", text.as_bytes(), &Expected::Absent).is_err(),
            "{text:?}"
        );
    }
    assert!(!chip_path(h.path(), "c").exists());
    let crlf = b"# Craft\r\n\tone\r\ntwo\r\n";
    put(h.path(), "c", crlf, &Expected::Absent).unwrap();
    assert_eq!(disk(h.path(), "c"), crlf);
    let err = check_text("c", "x\u{202e}y".as_bytes()).unwrap_err();
    assert!(err
        .to_string()
        .contains("hidden or direction character (U+202E)"));
}

#[test]
fn a_symlink_a_folder_and_a_fifo_in_the_chips_place_are_refused() {
    let h = home();
    let target = h.path().join("target.md");
    fs::write(&target, b"# target\n").unwrap();
    symlink(&target, chip_path(h.path(), "link")).unwrap();
    let err = put(h.path(), "link", b"# new\n", &Expected::Absent).unwrap_err();
    assert!(matches!(err, WriteError::NotRegular { .. }), "{err}");
    assert_eq!(fs::read(&target).unwrap(), b"# target\n");
    assert!(fs::symlink_metadata(chip_path(h.path(), "link"))
        .unwrap()
        .is_symlink());
    fs::create_dir(chip_path(h.path(), "folder")).unwrap();
    let err = put(h.path(), "folder", b"# new\n", &Expected::Absent).unwrap_err();
    assert!(matches!(err, WriteError::NotRegular { .. }), "{err}");
    let fifo = chip_path(h.path(), "fifo");
    let c = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
    // SAFETY: a valid C string.
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
    let err = put(h.path(), "fifo", b"# new\n", &Expected::Absent).unwrap_err();
    assert!(matches!(err, WriteError::NotRegular { .. }), "{err}");
    assert!(matches!(
        read_for_edit(h.path(), "fifo"),
        Err(WriteError::NotRegular { .. })
    ));
}

#[test]
fn chips_off_refuses_and_makes_no_folder() {
    let bare = tempfile::tempdir().unwrap();
    let err = put(bare.path(), "craft", b"# x\n", &Expected::Absent).unwrap_err();
    assert_eq!(
        err.to_string(),
        format!(
            "cyber: chips are off; create {} to turn them on.",
            dir(bare.path()).display()
        )
    );
    assert!(!dir(bare.path()).exists());
    assert!(!undo_dir(bare.path()).exists());
    assert!(matches!(
        undo(
            bare.path(),
            "craft",
            PersonConfirmed::for_test(Action::ChipUndo {
                name: "craft".into(),
                record_sha256: String::new()
            })
        ),
        Err(WriteError::Off(_))
    ));
}

#[test]
fn bad_names_are_refused_and_lower_cased_names_are_written() {
    let h = home();
    for bad in ["../x", "a/b", "a.b", "", "2fa", &"a".repeat(33)] {
        let err = put(h.path(), bad, b"# x\n", &Expected::Absent).unwrap_err();
        assert!(matches!(err, WriteError::BadName(_)), "{bad}");
    }
    let err = put(h.path(), "x\u{1b}[2J", b"# x\n", &Expected::Absent).unwrap_err();
    assert!(!err.to_string().contains('\u{1b}'), "{err:?}");
    let text = b"# Craft\n";
    write(
        h.path(),
        "CRAFT",
        text,
        &Expected::Absent,
        proof_write("craft", text),
    )
    .unwrap();
    assert_eq!(disk(h.path(), "craft"), text);
}

#[test]
fn changed_between_the_read_and_the_write() {
    let h = home();
    fs::write(chip_path(h.path(), "craft"), b"# one\n").unwrap();
    let read = read_for_edit(h.path(), "craft").unwrap().unwrap();
    fs::write(chip_path(h.path(), "craft"), b"# edited meanwhile\n").unwrap();
    let err = put(h.path(), "craft", b"# new\n", &Expected::Bytes(read.bytes)).unwrap_err();
    assert_eq!(
        err.to_string(),
        "cyber: craft changed since it was read; nothing written. Run the command again."
    );
    assert_eq!(disk(h.path(), "craft"), b"# edited meanwhile\n");
    let err = put(h.path(), "craft", b"# new\n", &Expected::Absent).unwrap_err();
    assert!(matches!(err, WriteError::Changed { .. }));
    fs::remove_file(chip_path(h.path(), "craft")).unwrap();
    let err = put(
        h.path(),
        "craft",
        b"# new\n",
        &Expected::Bytes(b"# edited meanwhile\n".to_vec()),
    )
    .unwrap_err();
    assert!(matches!(err, WriteError::Changed { .. }));
}

#[test]
fn a_new_chip_is_0600_and_a_replaced_chip_keeps_its_mode() {
    let h = home();
    put(h.path(), "new", b"# new\n", &Expected::Absent).unwrap();
    let mode = |n: &str| fs::metadata(chip_path(h.path(), n)).unwrap().mode() & 0o777;
    assert_eq!(mode("new"), 0o600);
    fs::write(chip_path(h.path(), "old"), b"# old\n").unwrap();
    fs::set_permissions(
        chip_path(h.path(), "old"),
        fs::Permissions::from_mode(0o640),
    )
    .unwrap();
    put(
        h.path(),
        "old",
        b"# older\n",
        &Expected::Bytes(b"# old\n".to_vec()),
    )
    .unwrap();
    assert_eq!(mode("old"), 0o640);
    let folder = fs::metadata(undo_dir(h.path())).unwrap().mode() & 0o777;
    assert_eq!(folder, 0o700);
    for n in ["new.json", "new.lock", "old.json"] {
        let m = fs::metadata(undo_dir(h.path()).join(n)).unwrap().mode() & 0o777;
        assert_eq!(m, 0o600, "{n}");
    }
}

#[test]
fn list_passes_over_the_temporary_file_and_sees_nothing_of_chips_undo() {
    let h = home();
    put(h.path(), "craft", b"# Craft\n", &Expected::Absent).unwrap();
    fs::write(
        dir(h.path()).join(".craft.md.0123456789abcdef.tmp"),
        b"# half\n",
    )
    .unwrap();
    let names: Vec<String> = super::super::list(h.path())
        .unwrap()
        .into_iter()
        .map(|l| l.name)
        .collect();
    assert_eq!(names, ["craft"]);
    assert!(undo_dir(h.path()).join("craft.json").exists());
    assert_eq!(super::super::deliverable(h.path()), ["craft"]);
}

#[test]
fn a_held_lock_makes_a_writer_wait_then_refuse() {
    let h = home();
    let held = lock(h.path(), "craft", LOCK_FAST).unwrap();
    let start = Instant::now();
    let err = write_waiting(
        h.path(),
        "craft",
        b"# x\n",
        &Expected::Absent,
        proof_write("craft", b"# x\n"),
        LOCK_FAST,
    )
    .unwrap_err();
    assert!(start.elapsed() >= LOCK_FAST);
    assert_eq!(
        err.to_string(),
        "cyber: craft is being written by another cyber; try again."
    );
    assert!(!chip_path(h.path(), "craft").exists());
    let err = undo_waiting(
        h.path(),
        "craft",
        PersonConfirmed::for_test(Action::ChipUndo {
            name: "craft".into(),
            record_sha256: String::new(),
        }),
        LOCK_FAST,
    )
    .unwrap_err();
    assert!(matches!(err, WriteError::Busy { .. }));
    assert!(lock(h.path(), "ops", LOCK_FAST).is_ok());
    drop(held);
    put(h.path(), "craft", b"# x\n", &Expected::Absent).unwrap();
}

#[test]
fn a_writer_waits_for_the_lock_and_goes_on_when_it_is_freed() {
    let h = home();
    let held = lock(h.path(), "craft", LOCK_FAST).unwrap();
    let path = h.path().to_owned();
    let t = thread::spawn(move || {
        write_waiting(
            &path,
            "craft",
            b"# waited\n",
            &Expected::Absent,
            proof_write("craft", b"# waited\n"),
            Duration::from_secs(10),
        )
    });
    thread::sleep(Duration::from_millis(150));
    drop(held);
    t.join().unwrap().unwrap();
    assert_eq!(disk(h.path(), "craft"), b"# waited\n");
}

#[test]
fn the_lock_gives_up_after_five_seconds() {
    assert_eq!(LOCK_WAIT, Duration::from_secs(5));
    assert_eq!(LOCK_POLL, Duration::from_millis(50));
}

#[test]
fn two_writers_never_leave_a_cut_chip() {
    let h = home();
    let a = "# A\n".to_owned() + &"a\n".repeat(3_000);
    let b = "# B\n".to_owned() + &"b\n".repeat(3_000);
    put(h.path(), "craft", b"# start\n", &Expected::Absent).unwrap();
    let mut threads = Vec::new();
    for text in [a.clone(), b.clone()] {
        let path = h.path().to_owned();
        let (a, b) = (a.clone(), b.clone());
        threads.push(thread::spawn(move || {
            for _ in 0..20 {
                let now = fs::read(chip_path(&path, "craft")).unwrap();
                let _ = write(
                    &path,
                    "craft",
                    text.as_bytes(),
                    &Expected::Bytes(now),
                    proof_write("craft", text.as_bytes()),
                );
                let seen = fs::read(chip_path(&path, "craft")).unwrap();
                assert!(
                    seen == a.as_bytes() || seen == b.as_bytes() || seen == b"# start\n",
                    "a cut chip: {} bytes",
                    seen.len()
                );
            }
        }));
    }
    for t in threads {
        t.join().unwrap();
    }
    let seen = disk(h.path(), "craft");
    assert!(seen == a.as_bytes() || seen == b.as_bytes());
}

#[test]
fn a_planted_file_or_link_at_a_temporary_name_is_not_followed_or_reused() {
    let h = home();
    let victim = h.path().join("victim.txt");
    fs::write(&victim, b"untouched").unwrap();
    let planted = dir(h.path()).join(".craft.md.aaaaaaaaaaaaaaaa.tmp");
    symlink(&victim, &planted).unwrap();
    let mut names = vec!["aaaaaaaaaaaaaaaa".to_owned(), "bbbbbbbbbbbbbbbb".to_owned()].into_iter();
    crate::util::write_atomic_unique_with(&chip_path(h.path(), "craft"), b"# ok\n", &mut || {
        names.next().unwrap()
    })
    .unwrap();
    assert_eq!(fs::read(&victim).unwrap(), b"untouched");
    assert_eq!(disk(h.path(), "craft"), b"# ok\n");
    assert!(fs::symlink_metadata(&planted).unwrap().is_symlink());
    let plain = dir(h.path()).join(".ops.md.cccccccccccccccc.tmp");
    fs::write(&plain, b"planted").unwrap();
    let mut names = vec!["cccccccccccccccc".to_owned(), "dddddddddddddddd".to_owned()].into_iter();
    crate::util::write_atomic_unique_with(&chip_path(h.path(), "ops"), b"# ops\n", &mut || {
        names.next().unwrap()
    })
    .unwrap();
    assert_eq!(fs::read(&plain).unwrap(), b"planted");
}

#[test]
fn an_edited_record_is_refused_and_the_chip_unchanged() {
    let h = home();
    put(h.path(), "craft", b"# one\n", &Expected::Absent).unwrap();
    put(
        h.path(),
        "craft",
        b"# two\n",
        &Expected::Bytes(b"# one\n".to_vec()),
    )
    .unwrap();
    let rec = record_path(h.path(), "craft");
    let at = "2026-12-10T14:02:00Z";
    let rec_json = |before: serde_json::Value, after: serde_json::Value| {
        serde_json::json!({"at": at, "before": before, "after": after}).to_string()
    };
    let cases: Vec<(&str, String)> = vec![
        (
            "over the cap",
            rec_json("x".repeat(9_001).into(), "# two\n".into()),
        ),
        (
            "control char",
            rec_json("a\u{1b}b".into(), "# two\n".into()),
        ),
        (
            "direction char",
            rec_json("a\u{202e}b".into(), "# two\n".into()),
        ),
        ("empty", rec_json("  ".into(), "# two\n".into())),
        ("equal", rec_json("# two\n".into(), "# two\n".into())),
        (
            "no after",
            serde_json::json!({"at": at, "before": "# one\n"}).to_string(),
        ),
        (
            "bad time",
            serde_json::json!({"at": "yesterday", "before": "# one\n", "after": "# two\n"})
                .to_string(),
        ),
        ("after not a string", rec_json("# one\n".into(), 5.into())),
        (
            "extra field",
            serde_json::json!({"at": at, "before": "# one\n", "after": "# two\n", "x": 1})
                .to_string(),
        ),
        ("not json", "undo please".to_owned()),
    ];
    for (what, body) in cases {
        fs::write(&rec, &body).unwrap();
        let err = undo(
            h.path(),
            "craft",
            PersonConfirmed::for_test(Action::ChipUndo {
                name: "craft".into(),
                record_sha256: digest(body.as_bytes()),
            }),
        )
        .unwrap_err();
        assert_eq!(
            err.to_string(),
            "cyber: the undo record for craft is not one cyber chip write made; nothing undone.",
            "{what}"
        );
        assert!(
            matches!(
                undo_record(h.path(), "craft"),
                Err(WriteError::BadRecord { .. })
            ),
            "{what}"
        );
        assert_eq!(disk(h.path(), "craft"), b"# two\n", "{what}");
        assert!(rec.exists(), "{what}: left for the person to look at");
    }
    fs::remove_file(&rec).unwrap();
    symlink(chip_path(h.path(), "craft"), &rec).unwrap();
    assert!(matches!(
        undo_record(h.path(), "craft"),
        Err(WriteError::BadRecord { .. })
    ));
}

#[test]
fn a_record_whose_after_is_not_on_disk_is_not_undoable() {
    let h = home();
    fs::write(chip_path(h.path(), "craft"), b"# mine\n").unwrap();
    fs::create_dir_all(undo_dir(h.path())).unwrap();
    let body =
        r##"{"at":"2026-12-10T14:02:00Z","before":"# planted\n","after":"# something else\n"}"##;
    fs::write(record_path(h.path(), "craft"), body).unwrap();
    assert!(!undo_record(h.path(), "craft").unwrap().unwrap().undoable);
    let err = undo(
        h.path(),
        "craft",
        PersonConfirmed::for_test(Action::ChipUndo {
            name: "craft".into(),
            record_sha256: digest(body.as_bytes()),
        }),
    )
    .unwrap_err();
    assert!(matches!(err, WriteError::ChangedAfterWrite { .. }));
    assert_eq!(disk(h.path(), "craft"), b"# mine\n");
}

#[test]
fn a_record_replaced_between_the_question_and_the_yes_is_refused() {
    let h = home();
    put(h.path(), "craft", b"# one\n", &Expected::Absent).unwrap();
    put(
        h.path(),
        "craft",
        b"# two\n",
        &Expected::Bytes(b"# one\n".to_vec()),
    )
    .unwrap();
    let shown = undo_record(h.path(), "craft").unwrap().unwrap();
    let swapped = r##"{"at":"2026-12-10T14:02:00Z","before":"# swapped in\n","after":"# two\n"}"##;
    fs::write(record_path(h.path(), "craft"), swapped).unwrap();
    let err = undo(
        h.path(),
        "craft",
        PersonConfirmed::for_test(Action::ChipUndo {
            name: "craft".into(),
            record_sha256: shown.record_sha256,
        }),
    )
    .unwrap_err();
    assert_eq!(
        err.to_string(),
        "cyber: the undo record for craft changed since you were asked; nothing undone."
    );
    assert_eq!(disk(h.path(), "craft"), b"# two\n");
}

#[test]
fn a_proof_for_another_name_other_bytes_or_another_action_is_refused() {
    let h = home();
    let text = b"# Craft\n";
    let wrong = [
        proof_write("ops", text),
        proof_write("craft", b"# Other\n"),
        PersonConfirmed::for_test(Action::ChipUndo {
            name: "craft".into(),
            record_sha256: digest(text),
        }),
    ];
    for proof in wrong {
        let err = write(h.path(), "craft", text, &Expected::Absent, proof).unwrap_err();
        assert_eq!(err, WriteError::WrongProof);
    }
    assert!(!chip_path(h.path(), "craft").exists());
    put(h.path(), "craft", text, &Expected::Absent).unwrap();
    let hash = undo_record(h.path(), "craft")
        .unwrap()
        .unwrap()
        .record_sha256;
    for proof in [
        proof_write("craft", text),
        PersonConfirmed::for_test(Action::ChipUndo {
            name: "ops".into(),
            record_sha256: hash,
        }),
    ] {
        assert_eq!(
            undo(h.path(), "craft", proof).unwrap_err(),
            WriteError::WrongProof
        );
    }
    assert!(chip_path(h.path(), "craft").exists());
}

#[test]
fn the_log_has_one_line_per_write_and_undo_with_sizes_and_hashes_and_no_text() {
    let h = home();
    let secret = "# Craft\nsecret-marker-4417\n";
    put(h.path(), "craft", secret.as_bytes(), &Expected::Absent).unwrap();
    put(
        h.path(),
        "craft",
        b"# Craft v2\n",
        &Expected::Bytes(secret.as_bytes().to_vec()),
    )
    .unwrap();
    undo_now(h.path(), "craft").unwrap();
    let _ = put(h.path(), "craft", b"", &Expected::Absent);
    let _ = put(h.path(), "craft", b"# x\n", &Expected::Absent);
    let lines = log_lines(h.path());
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(lines.iter().all(|l| !l.contains("secret-marker")));
    let v: Vec<serde_json::Value> = lines
        .iter()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(v[0]["action"], "chip-write");
    assert_eq!(v[0]["target"], "craft");
    assert_eq!(v[0]["via"], "cli");
    assert_eq!(v[0]["v"], 1);
    assert!(v[0]["chip_before"].is_null());
    assert_eq!(v[0]["chip_after"]["bytes"], secret.len());
    assert_eq!(v[0]["chip_after"]["sha256"], digest(secret.as_bytes()));
    assert_eq!(v[1]["chip_before"]["sha256"], digest(secret.as_bytes()));
    assert_eq!(v[2]["action"], "chip-undo");
    assert_eq!(v[2]["chip_before"]["sha256"], digest(b"# Craft v2\n"));
    assert_eq!(v[2]["chip_after"]["sha256"], digest(secret.as_bytes()));
    put(h.path(), "ops", b"# Ops\n", &Expected::Absent).unwrap();
    undo_now(h.path(), "ops").unwrap();
    let last: serde_json::Value =
        serde_json::from_str(log_lines(h.path()).last().unwrap()).unwrap();
    assert!(last["chip_after"].is_null());
    assert_eq!(last["chip_before"]["sha256"], digest(b"# Ops\n"));
}

#[test]
fn a_failed_record_write_removes_the_old_record_and_says_so() {
    let h = home();
    put(h.path(), "craft", b"# one\n", &Expected::Absent).unwrap();
    assert!(record_path(h.path(), "craft").exists());
    FAIL_RECORD.with(|f| f.set(true));
    let w = put(
        h.path(),
        "craft",
        b"# two\n",
        &Expected::Bytes(b"# one\n".to_vec()),
    )
    .unwrap();
    assert!(matches!(w.undo, UndoStatus::Failed(_)));
    assert_eq!(disk(h.path(), "craft"), b"# two\n");
    assert!(!record_path(h.path(), "craft").exists());
}

#[test]
fn a_record_exists_only_for_a_write_that_happened() {
    let h = home();
    fs::write(chip_path(h.path(), "craft"), b"# one\n").unwrap();
    let _ = put(h.path(), "craft", b"# two\n", &Expected::Absent);
    assert!(!record_path(h.path(), "craft").exists());
    let _ = put(h.path(), "bad", b"\x1b", &Expected::Absent);
    assert!(!record_path(h.path(), "bad").exists());
    put(h.path(), "good", b"# g\n", &Expected::Absent).unwrap();
    let rec = fs::metadata(record_path(h.path(), "good"))
        .unwrap()
        .modified()
        .unwrap();
    let chip = fs::metadata(chip_path(h.path(), "good"))
        .unwrap()
        .modified()
        .unwrap();
    assert!(rec >= chip);
}

#[test]
fn a_leftover_temporary_chip_is_removed_by_the_next_write_and_by_the_sweep() {
    let h = home();
    let a = dir(h.path()).join(".craft.md.0123456789abcdef.tmp");
    let other = dir(h.path()).join(".ops.md.0123456789abcdef.tmp");
    let odd = dir(h.path()).join(".craft.md.notsixteen.tmp");
    for p in [&a, &other, &odd] {
        fs::write(p, b"# half\n").unwrap();
    }
    put(h.path(), "craft", b"# new\n", &Expected::Absent).unwrap();
    assert!(!a.exists(), "this name's leftover is gone");
    assert!(
        other.exists(),
        "another name's is not this write's to remove"
    );
    assert!(odd.exists(), "a name off the pattern is left alone");
    sweep_writes(h.path(), SystemTime::now());
    assert!(other.exists(), "fresh");
    sweep_writes(
        h.path(),
        SystemTime::now() + Duration::from_secs(2 * 86_400),
    );
    assert!(!other.exists());
    assert!(odd.exists());
}

#[test]
fn the_sweep_removes_old_records_and_never_a_lock_and_skips_a_held_name() {
    let h = home();
    put(h.path(), "craft", b"# one\n", &Expected::Absent).unwrap();
    put(h.path(), "ops", b"# one\n", &Expected::Absent).unwrap();
    let later = SystemTime::now() + Duration::from_secs(91 * 86_400);
    sweep_writes(
        h.path(),
        SystemTime::now() + Duration::from_secs(89 * 86_400),
    );
    assert!(record_path(h.path(), "craft").exists());
    let held = lock(h.path(), "ops", LOCK_FAST).unwrap();
    sweep_writes(h.path(), later);
    assert!(!record_path(h.path(), "craft").exists());
    assert!(record_path(h.path(), "ops").exists(), "held: skipped");
    drop(held);
    sweep_writes(h.path(), later);
    assert!(!record_path(h.path(), "ops").exists());
    assert!(lock_path(h.path(), "craft").exists());
    assert!(lock_path(h.path(), "ops").exists());
    let bare = tempfile::tempdir().unwrap();
    super::super::sweep(bare.path(), later);
    assert!(!undo_dir(bare.path()).exists());
}

#[test]
fn read_source_reads_as_chips_are_read() {
    let h = home();
    let f = h.path().join("src.md");
    fs::write(&f, b"# src\n").unwrap();
    assert_eq!(read_source(&f, "craft").unwrap(), b"# src\n");
    fs::write(&f, vec![b'a'; 9_000]).unwrap();
    assert_eq!(read_source(&f, "craft").unwrap().len(), 9_000);
    fs::write(&f, vec![b'a'; 9_412]).unwrap();
    assert_eq!(
        read_source(&f, "craft").unwrap_err().to_string(),
        "cyber: craft would be 9 412 bytes, over the 9 000-byte cap; nothing written."
    );
    let link = h.path().join("link.md");
    symlink(&f, &link).unwrap();
    assert!(matches!(
        read_source(&link, "craft"),
        Err(WriteError::NotRegular { .. })
    ));
    assert!(matches!(
        read_source(h.path(), "craft"),
        Err(WriteError::NotRegular { .. })
    ));
    let fifo = h.path().join("fifo");
    let c = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
    // SAFETY: a valid C string.
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
    assert!(matches!(
        read_source(&fifo, "craft"),
        Err(WriteError::NotRegular { .. })
    ));
    assert!(read_source(&h.path().join("missing"), "craft").is_err());
}

#[test]
fn messages_escape_what_came_from_outside() {
    let e = WriteError::BadName("a\u{1b}[2Jb".into());
    assert!(!e.to_string().contains('\u{1b}'));
    assert!(e.to_string().contains("\\u{1b}"));
}

fn proof_on() -> PersonConfirmed {
    PersonConfirmed::for_test(Action::ChipsOn)
}

#[test]
fn turning_chips_on_creates_only_the_folder_with_mode_0700() {
    let bare = tempfile::tempdir().unwrap();
    let made = turn_on(bare.path(), proof_on()).unwrap();
    assert_eq!(made, dir(bare.path()));
    let meta = fs::metadata(&made).unwrap();
    assert!(meta.is_dir());
    assert_eq!(meta.permissions().mode() & 0o777, 0o700);
    assert_eq!(fs::read_dir(&made).unwrap().count(), 0);
    let top: Vec<_> = fs::read_dir(bare.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(top, ["chips"]);
}

#[test]
fn turning_chips_on_refuses_a_proof_made_for_another_action() {
    let bare = tempfile::tempdir().unwrap();
    let wrong = PersonConfirmed::for_test(Action::ChipUndo {
        name: "craft".into(),
        record_sha256: String::new(),
    });
    assert_eq!(
        turn_on(bare.path(), wrong).unwrap_err(),
        WriteError::WrongProof
    );
    assert!(!dir(bare.path()).exists());
}

#[test]
fn turning_chips_on_refuses_when_the_folder_exists_and_touches_nothing() {
    let h = home();
    fs::write(chip_path(h.path(), "craft"), "# Craft\n").unwrap();
    let err = turn_on(h.path(), proof_on()).unwrap_err();
    assert_eq!(err, WriteError::AlreadyOn(dir(h.path())));
    assert!(err.to_string().contains("already on"), "{err}");
    assert_eq!(disk(h.path(), "craft"), b"# Craft\n");
}

#[test]
fn a_write_never_turns_chips_on() {
    let bare = tempfile::tempdir().unwrap();
    assert!(put(bare.path(), "craft", b"# x\n", &Expected::Absent).is_err());
    assert!(!dir(bare.path()).exists());
}
