use super::*;

fn home_with(chips: &[(&str, &[u8])]) -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir(home.path())).unwrap();
    for (file, bytes) in chips {
        fs::write(dir(home.path()).join(file), bytes).unwrap();
    }
    home
}

#[test]
fn names_are_lower_case_letters_digits_and_dashes() {
    assert_eq!(name("craft").as_deref(), Some("craft"));
    assert_eq!(name("CRAFT").as_deref(), Some("craft"));
    assert_eq!(name("ops-2").as_deref(), Some("ops-2"));
    assert_eq!(name("../x"), None);
    assert_eq!(name("a.b"), None);
    assert_eq!(name("2fa"), None);
    assert_eq!(name("-x"), None);
    assert_eq!(name(""), None);
    let longest = format!("a{}", "b".repeat(31));
    assert_eq!(name(&longest).as_deref(), Some(longest.as_str()));
    assert_eq!(name(&format!("a{}", "b".repeat(32))), None);
}

#[test]
fn only_the_first_non_empty_line_names_a_chip() {
    assert_eq!(named_in("chip: craft").as_deref(), Some("craft"));
    assert_eq!(
        named_in("\n \t\n\nchip: craft\nbuild it").as_deref(),
        Some("craft")
    );
    assert_eq!(
        named_in("\t chip:\tcraft \t\r\nmore").as_deref(),
        Some("craft")
    );
    assert_eq!(named_in("CHIP: Craft").as_deref(), Some("craft"));
    assert_eq!(named_in("chip:craft").as_deref(), Some("craft"));
    assert_eq!(named_in("chip: craft please"), None);
    assert_eq!(named_in("chip: ../x"), None);
    assert_eq!(named_in("chip:"), None);
    assert_eq!(named_in("chips: craft"), None);
    assert_eq!(named_in(""), None);
    assert_eq!(named_in("fix the bug\n\n\n\nchip: craft"), None);
}

#[test]
fn pasted_yaml_and_this_design_name_nothing() {
    let yaml = "---\ntitle: notes\nchip: craft\n---\nbody";
    assert_eq!(named_in(yaml), None);
    let design = include_str!("../../../../docs/designs/chips.md");
    assert_eq!(named_in(design), None);
}

#[test]
fn a_chip_at_the_cap_is_read_and_one_byte_more_is_not() {
    let at = vec![b'x'; CAP as usize];
    let over = vec![b'x'; CAP as usize + 1];
    let home = home_with(&[("at.md", &at), ("over.md", &over)]);
    let chip = read(home.path(), "at").unwrap();
    assert_eq!(chip.text.len(), CAP as usize);
    assert_eq!(
        read(home.path(), "over"),
        Err(Miss::OverCap { bytes: CAP + 1 })
    );
}

#[test]
fn a_chip_is_delivered_byte_for_byte_under_its_header() {
    let home = home_with(&[("craft.md", b"# UI work\r\n\r\nNo slop.\r\n")]);
    let chip = read(home.path(), "CRAFT").unwrap();
    assert_eq!(chip.name, "craft");
    assert_eq!(
        chip.delivered(),
        "hippo chip: craft\n\n# UI work\r\n\r\nNo slop.\r\n"
    );
}

#[test]
fn empty_whitespace_and_non_utf8_chips_are_unreadable() {
    let home = home_with(&[
        ("empty.md", b""),
        ("blank.md", b" \n\t\n"),
        ("latin.md", b"caf\xe9"),
    ]);
    for (n, why) in [
        ("empty", Unreadable::Empty),
        ("blank", Unreadable::Empty),
        ("latin", Unreadable::NotUtf8),
    ] {
        assert_eq!(read(home.path(), n), Err(Miss::Unreadable(why)), "{n}");
    }
}

#[test]
fn missing_and_invalid_names_are_no_such_chip() {
    let home = home_with(&[("craft.md", b"text")]);
    assert_eq!(read(home.path(), "ops"), Err(Miss::NoSuchChip));
    assert_eq!(read(home.path(), "../craft"), Err(Miss::NoSuchChip));
    assert_eq!(read(home.path(), "craft.md"), Err(Miss::NoSuchChip));
    let none = tempfile::tempdir().unwrap();
    assert_eq!(read(none.path(), "craft"), Err(Miss::NoSuchChip));
}

#[cfg(unix)]
#[test]
fn a_symlink_and_a_fifo_are_refused_without_blocking() {
    let home = home_with(&[]);
    let outside = home.path().join("outside.md");
    fs::write(&outside, "someone else's text").unwrap();
    std::os::unix::fs::symlink(&outside, dir(home.path()).join("link.md")).unwrap();
    let fifo = dir(home.path()).join("pipe.md");
    let c = std::ffi::CString::new(fifo.as_os_str().as_encoded_bytes()).unwrap();
    // SAFETY: `c` is a valid NUL-terminated path.
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
    let not_regular = Err(Miss::Unreadable(Unreadable::NotRegular));
    assert_eq!(read(home.path(), "link"), not_regular);
    assert_eq!(read(home.path(), "pipe"), not_regular);
    fs::create_dir(dir(home.path()).join("folder.md")).unwrap();
    assert_eq!(read(home.path(), "folder"), not_regular);
}

#[test]
fn miss_lines_name_a_fix() {
    let listed: Vec<String> = ["architect", "craft", "ops"].map(String::from).to_vec();
    assert_eq!(
        miss_line("crafts", Miss::NoSuchChip, &listed),
        "hippo: no chip named crafts. Chips: architect, craft, ops (hippo chip list)."
    );
    assert_eq!(
        miss_line("../x", Miss::NoSuchChip, &[]),
        "hippo: no chip by that name. Chips: none (hippo chip list)."
    );
    assert_eq!(
        miss_line("craft", Miss::OverCap { bytes: 11_204 }, &listed),
        "hippo: chip craft is 11 204 bytes, over the 9 000-byte cap; not loaded. Shorten $HIPPO_HOME/chips/craft.md."
    );
    assert_eq!(
        miss_line("craft", Miss::Unreadable(Unreadable::NotRegular), &listed),
        "hippo: chip craft is not a regular file; not loaded. Make $HIPPO_HOME/chips/craft.md a plain file."
    );
    assert_eq!(
        refusal_line("craft", "ops"),
        "hippo: this session already has chip craft. Start a new session with \"chip: ops\"."
    );
}

#[test]
fn a_no_such_chip_line_lists_at_most_ten() {
    let listed: Vec<String> = (0..13).map(|i| format!("c{i:02}")).collect();
    let line = miss_line("x", Miss::NoSuchChip, &listed);
    assert!(
        line.ends_with("c08, c09 and 3 more (hippo chip list)."),
        "{line}"
    );
}

#[test]
fn byte_counts_are_grouped_in_threes() {
    assert_eq!(grouped(7), "7");
    assert_eq!(grouped(900), "900");
    assert_eq!(grouped(9_000), "9 000");
    assert_eq!(grouped(1_234_567), "1 234 567");
}

#[test]
fn the_list_is_sorted_and_says_what_is_wrong() {
    let over = vec![b'x'; CAP as usize + 1];
    let home = home_with(&[
        ("ops.md", b"Operations, no heading\n"),
        ("craft.md", b"intro\n## Sub\n# UI work \nmore"),
        ("Bad_Name.md", b"text"),
        ("big.md", &over),
        ("empty.md", b""),
        (".hidden.md", b"text"),
        ("notes.txt", b"text"),
    ]);
    fs::create_dir(dir(home.path()).join("folder.md")).unwrap();
    let listed = list(home.path()).unwrap();
    let rows: Vec<(&str, Option<&str>, Option<Problem>)> = listed
        .iter()
        .map(|l| (l.name.as_str(), l.heading.as_deref(), l.problem))
        .collect();
    assert_eq!(
        rows,
        [
            ("Bad_Name", None, Some(Problem::BadName)),
            ("big", None, Some(Problem::OverCap)),
            ("craft", Some("UI work"), None),
            ("empty", None, Some(Problem::Unreadable(Unreadable::Empty))),
            ("ops", None, None),
        ]
    );
    assert_eq!(deliverable(home.path()), ["craft", "ops"]);
}

#[test]
fn no_folder_means_chips_are_off_and_there_is_no_list() {
    let home = tempfile::tempdir().unwrap();
    assert!(!on(home.path()));
    assert_eq!(list(home.path()), None);
    fs::create_dir(dir(home.path())).unwrap();
    assert!(on(home.path()));
    assert_eq!(list(home.path()), Some(Vec::new()));
}

#[test]
fn state_round_trips_and_a_generated_id_writes_none() {
    let home = tempfile::tempdir().unwrap();
    let at = OffsetDateTime::from_unix_timestamp(1_765_000_000).unwrap();
    let state = State {
        chip: Some("craft".to_owned()),
        at,
        via: None,
        from: None,
        held_out: None,
        arm: None,
    };
    assert!(state.save(home.path(), "s-1", &IdSource::Input).unwrap());
    assert_eq!(State::load(home.path(), "s-1"), Some(state.clone()));
    let text = fs::read_to_string(state_path(home.path(), "s-1")).unwrap();
    assert_eq!(text, r#"{"chip":"craft","at":"2025-12-06T05:46:40Z"}"#);

    assert!(!state
        .save(home.path(), "gen", &IdSource::Generated)
        .unwrap());
    assert!(!state_path(home.path(), "gen").exists());
    assert_eq!(State::load(home.path(), "gen"), None);
}

#[test]
fn a_state_path_never_leaves_its_folder() {
    let home = Path::new("/h");
    for id in ["../../etc/passwd", "a/b", ""] {
        let p = state_path(home, id);
        assert_eq!(p.parent(), Some(state_dir(home).as_path()), "{id}");
    }
}

#[test]
fn a_corrupt_state_or_one_naming_no_chip_reads_as_none() {
    let home = tempfile::tempdir().unwrap();
    fs::create_dir_all(state_dir(home.path())).unwrap();
    fs::write(state_path(home.path(), "a"), "{not json").unwrap();
    fs::write(
        state_path(home.path(), "b"),
        r#"{"chip":"../x","at":"2025-12-06T05:46:40Z"}"#,
    )
    .unwrap();
    assert_eq!(State::load(home.path(), "a"), None);
    assert_eq!(State::load(home.path(), "b"), None);
    // No chip and no reason is no state either.
    fs::write(
        state_path(home.path(), "c"),
        r#"{"at":"2025-12-06T05:46:40Z"}"#,
    )
    .unwrap();
    assert_eq!(State::load(home.path(), "c"), None);
}

#[test]
fn a_settled_state_has_no_chip_and_says_why_and_where_a_default_came_from() {
    let home = tempfile::tempdir().unwrap();
    let at = OffsetDateTime::from_unix_timestamp(1_765_000_000).unwrap();
    let gave = State {
        chip: Some("craft".to_owned()),
        at,
        via: Some(Via::Default),
        from: Some(From::Project),
        held_out: None,
        arm: None,
    };
    assert!(gave.save(home.path(), "a", &IdSource::Input).unwrap());
    assert_eq!(
        fs::read_to_string(state_path(home.path(), "a")).unwrap(),
        r#"{"chip":"craft","at":"2025-12-06T05:46:40Z","via":"default","from":"project"}"#
    );
    assert_eq!(State::load(home.path(), "a"), Some(gave));
    for (via, word) in [
        (Via::Named, "named"),
        (Via::OverCap, "over-cap"),
        (Via::Unreadable, "unreadable"),
        (Via::NoSuchChip, "no-such-chip"),
        (Via::None, "none"),
        (Via::Resumed, "resumed"),
    ] {
        let settled = State {
            chip: None,
            at,
            via: Some(via),
            from: None,
            held_out: None,
            arm: None,
        };
        assert!(settled.save(home.path(), "b", &IdSource::Input).unwrap());
        assert_eq!(
            fs::read_to_string(state_path(home.path(), "b")).unwrap(),
            format!(r#"{{"at":"2025-12-06T05:46:40Z","via":"{word}"}}"#)
        );
        assert_eq!(State::load(home.path(), "b"), Some(settled));
    }
}

#[test]
fn a_held_out_state_keeps_the_withheld_chip_and_its_arm_and_never_a_stray_name() {
    let home = tempfile::tempdir().unwrap();
    let at = OffsetDateTime::from_unix_timestamp(1_765_000_000).unwrap();
    let held = State {
        chip: None,
        at,
        via: Some(Via::HeldOut),
        from: Some(From::Profile),
        held_out: Some("craft".to_owned()),
        arm: Some(Arm::Holdout),
    };
    assert!(held.save(home.path(), "h", &IdSource::Input).unwrap());
    assert_eq!(
        fs::read_to_string(state_path(home.path(), "h")).unwrap(),
        concat!(
            r#"{"at":"2025-12-06T05:46:40Z","via":"held-out","from":"profile","#,
            r#""held_out":"craft","arm":"holdout"}"#
        )
    );
    assert_eq!(State::load(home.path(), "h"), Some(held.clone()));
    // A crossover: a chip loaded later keeps what was withheld.
    let crossed = State {
        chip: Some("ops".to_owned()),
        via: Some(Via::Named),
        ..held
    };
    assert!(crossed.save(home.path(), "h", &IdSource::Input).unwrap());
    assert_eq!(State::load(home.path(), "h"), Some(crossed));
    // The chip arm keeps its arm beside the chip.
    fs::write(
        state_path(home.path(), "c"),
        r#"{"chip":"craft","at":"2025-12-06T05:46:40Z","via":"default","from":"env","arm":"chip"}"#,
    )
    .unwrap();
    assert_eq!(State::load(home.path(), "c").unwrap().arm, Some(Arm::Chip));
    // A withheld name that isn't a chip name is no state.
    fs::write(
        state_path(home.path(), "x"),
        r#"{"at":"2025-12-06T05:46:40Z","via":"held-out","held_out":"../x","arm":"holdout"}"#,
    )
    .unwrap();
    assert_eq!(State::load(home.path(), "x"), None);
}

fn entries(list: &[&str]) -> Vec<Entry> {
    let list: Vec<String> = list.iter().map(|s| (*s).to_owned()).collect();
    parse_entries(&list, Some(Path::new("/Users/me")))
}

#[test]
fn entries_parse_as_the_design_writes_them_and_the_rest_are_named() {
    assert_eq!(
        entries(&[
            "profile:work=craft",
            "profile:codex=Ops",
            "project:/Users/me/code/site=ui",
            "project:~/code/api=ops",
        ]),
        [
            Entry::Profile {
                profile: "work".into(),
                chip: "craft".into()
            },
            Entry::Profile {
                profile: "codex".into(),
                chip: "ops".into()
            },
            Entry::Project {
                folder: "/Users/me/code/site".into(),
                chip: "ui".into()
            },
            Entry::Project {
                folder: "/Users/me/code/api".into(),
                chip: "ops".into()
            },
        ]
    );
    for bad in [
        "craft",
        "profile:work",
        "profile:=craft",
        "profile:a b=craft",
        "profile:work=../x",
        "project:site=craft",
        "project:/a/../b=craft",
        "project:~x=craft",
        "team:x=craft",
        "",
    ] {
        assert!(entry_problem(bad).is_some(), "{bad}");
        assert!(entries(&[bad]).is_empty(), "{bad}");
    }
    assert_eq!(entry_problem("profile:work=craft"), None);
    // `~/` needs a home.
    assert!(parse_entries(&["project:~/a=x".to_owned()], None).is_empty());
    assert_eq!(
        normalise_entry(" project:/a/b = UI ").as_deref(),
        Ok("project:/a/b=ui")
    );
}

#[test]
fn the_environment_beats_a_project_and_a_project_beats_a_profile() {
    let e = entries(&[
        "profile:work=profile-chip",
        "project:/u/code=outer",
        "project:/u/code/site=inner",
    ]);
    let at = |profile: &str, folder: &str, env: Option<&str>| {
        default_for(&e, profile, Path::new(folder), env)
    };
    let got = |name: &str, from| Some((name.to_owned(), from));
    assert_eq!(at("work", "/u/code/site", Some("e")), got("e", From::Env));
    // The longest folder that holds the session's folder wins.
    assert_eq!(
        at("work", "/u/code/site/src", None),
        got("inner", From::Project)
    );
    assert_eq!(
        at("work", "/u/code/other", None),
        got("outer", From::Project)
    );
    assert_eq!(at("work", "/u/code", None), got("outer", From::Project));
    // `/u/codex` is not inside `/u/code`.
    assert_eq!(
        at("work", "/u/codex", None),
        got("profile-chip", From::Profile)
    );
    assert_eq!(
        at("work", "/elsewhere", None),
        got("profile-chip", From::Profile)
    );
    assert_eq!(at("other", "/elsewhere", None), None);
    assert_eq!(default_for(&[], "work", Path::new("/x"), None), None);
}

#[test]
fn a_symbolic_link_to_a_project_folder_still_matches_it() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().canonicalize().unwrap().join("code");
    fs::create_dir_all(real.join("src")).unwrap();
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let e = parse_entries(&[format!("project:{}=ui", real.display())], None);
    assert_eq!(
        default_for(&e, "p", &link.join("src"), None),
        Some(("ui".to_owned(), From::Project))
    );
}

#[test]
fn an_environment_value_counts_only_when_it_is_not_blank() {
    assert_eq!(env_chip(None), None);
    assert_eq!(env_chip(Some("".into())), None);
    assert_eq!(env_chip(Some("  ".into())), None);
    assert_eq!(env_chip(Some(" craft ".into())).as_deref(), Some("craft"));
}

#[test]
fn sweep_removes_state_older_than_90_days_only() {
    let home = tempfile::tempdir().unwrap();
    let d = state_dir(home.path());
    fs::create_dir_all(d.join("sub")).unwrap();
    for f in ["old.json", "new.json", ".old.json.tmp"] {
        fs::write(d.join(f), "{}").unwrap();
    }
    let now = SystemTime::now();
    let past = now - Duration::from_secs((KEEP_DAYS + 1) * 86_400);
    for f in ["old.json", ".old.json.tmp"] {
        fs::File::options()
            .write(true)
            .open(d.join(f))
            .unwrap()
            .set_modified(past)
            .unwrap();
    }
    sweep(home.path(), now);
    assert!(!d.join("old.json").exists());
    assert!(d.join("new.json").exists());
    assert!(d.join(".old.json.tmp").exists());
    assert!(d.join("sub").is_dir());
}
