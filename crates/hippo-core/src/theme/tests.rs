use super::*;

/// A complete style written for the tests, every one of the 31 keys.
fn full_style() -> Map<String, Value> {
    STYLE_KEYS
        .iter()
        .enumerate()
        .map(|(i, (k, _))| {
            (
                k.to_string(),
                Value::String(format!("#{:02x}{:02x}{:02x}", i, i, i)),
            )
        })
        .collect()
}

fn family(extra_theme: &str, style: &Map<String, Value>) -> String {
    format!(
        r##"{{"name":"Harbour","author":"A. Person","themes":[{{"name":"Harbour Dark","appearance":"dark","style":{}{}}}]}}"##,
        Value::Object(style.clone()),
        extra_theme
    )
}

/// The themes of a family text, through the strict check.
fn themes_of(text: &str) -> Vec<Theme> {
    check_desktop_theme(text).unwrap().themes()
}

#[test]
fn builtin_themes_have_every_key_and_no_warnings() {
    let [light, dark] = builtin();
    assert_eq!(light.name, "Hippo Light");
    assert_eq!(dark.name, "Hippo Dark");
    assert_eq!(light.appearance, Appearance::Light);
    for t in [&light, &dark] {
        assert!(t.warnings.is_empty(), "{:?}", t.warnings);
        assert_eq!(t.font_size, 13.0);
        assert!(t.font_family.is_none());
    }
    assert_eq!(light.colors.window, Rgba(0xFAFAFAFF));
    assert_eq!(dark.colors.window, Rgba(0x0A0A0AFF));
    assert_eq!(dark.colors.focus, Rgba(0xEDEDEDFF));
    assert_eq!(dark.colors.success, dark.colors.created);
}

#[test]
fn builtin_files_pass_the_strict_check() {
    for text in [LIGHT_JSON, DARK_JSON] {
        let file = check_desktop_theme(text).unwrap();
        assert_eq!(file.name, "Hippo");
        assert_eq!(file.author, "hippo contributors");
        assert_eq!(file.themes.len(), 1);
        assert_eq!(file.themes()[0].warnings.len(), 0);
    }
}

#[test]
fn the_style_key_table_covers_every_colour_and_every_builtin_file_sets_every_key() {
    assert_eq!(STYLE_KEYS.len(), 31);
    let mut keys: Vec<&str> = STYLE_KEYS.iter().map(|(k, _)| *k).collect();
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), 31, "no key twice");
    for field in ColorField::ALL {
        assert!(
            STYLE_KEYS.iter().any(|(_, f)| f.contains(&field)),
            "{} is fed by no key",
            field.name()
        );
    }
    for text in [LIGHT_JSON, DARK_JSON] {
        let v: Value = serde_json::from_str(text).unwrap();
        let style = v["themes"][0]["style"].as_object().unwrap();
        assert_eq!(style.len(), 31);
        for (k, _) in STYLE_KEYS {
            assert!(style.contains_key(k), "built-in file lacks {k}");
        }
    }
}

#[test]
fn colours() {
    assert_eq!(parse_colour("#112233"), Some(Rgba(0x112233ff)));
    assert_eq!(parse_colour("#AbCdEf80"), Some(Rgba(0xabcdef80)));
    for bad in [
        "#fff", "112233", "#12345", "#gggggg", "#1122334", "", "#é12345",
    ] {
        assert_eq!(parse_colour(bad), None, "{bad}");
    }
}

#[test]
fn a_family_with_and_without_the_hippo_object() {
    let style = full_style();
    let plain = themes_of(&family("", &style));
    assert_eq!(plain.len(), 1);
    assert!(plain[0].warnings.is_empty());
    assert_eq!(plain[0].font_size, 13.0);
    assert_eq!(plain[0].font_family, None);
    assert_eq!(
        Some(plain[0].colors.window),
        parse_colour(style["background"].as_str().unwrap())
    );

    let with = themes_of(&family(
        r#","hippo":{"font_family":"IBM Plex Sans","font_size":16}"#,
        &style,
    ));
    assert_eq!(with[0].font_family.as_deref(), Some("IBM Plex Sans"));
    assert_eq!(with[0].font_size, 16.0);
}

#[test]
fn each_fallback_row() {
    // Dock: panel.background, then surface.background.
    let mut style = full_style();
    style.remove("panel.background");
    let t = &themes_of(&family("", &style))[0];
    assert_eq!(pick(&style, F::Dock), Some(t.colors.dock));
    assert_eq!(
        Some(t.colors.dock),
        parse_colour(style["surface.background"].as_str().unwrap())
    );
    assert!(t.warnings.is_empty());
    // Centre pane: editor.background, then background.
    let mut style = full_style();
    style.remove("editor.background");
    let t = &themes_of(&family("", &style))[0];
    assert_eq!(t.colors.centre, t.colors.window);
    // Pickers: elevated_surface, then surface.
    let mut style = full_style();
    style.remove("elevated_surface.background");
    let t = &themes_of(&family("", &style))[0];
    assert_eq!(
        Some(t.colors.elevated),
        parse_colour(style["surface.background"].as_str().unwrap())
    );
    // Hover and selected rows.
    let mut style = full_style();
    style.remove("ghost_element.hover");
    style.remove("ghost_element.selected");
    let t = &themes_of(&family("", &style))[0];
    assert_eq!(
        Some(t.colors.hover),
        parse_colour(style["element.hover"].as_str().unwrap())
    );
    assert_eq!(
        Some(t.colors.selected),
        parse_colour(style["element.selected"].as_str().unwrap())
    );
    // Fallbacks do not chain: with neither dock key, the built-in dock is used.
    let mut style = full_style();
    style.remove("panel.background");
    style.remove("surface.background");
    let t = &themes_of(&family("", &style))[0];
    assert_eq!(t.colors.dock, builtin_for(Appearance::Dark).colors.dock);
    assert_eq!(t.warnings.len(), 1);
    assert!(t.warnings[0].contains("dock"));
}

fn strict(style: &str, hippo: &str) -> String {
    format!(
        r##"{{"name":"P","author":"Someone","themes":[{{"name":"T","appearance":"light","style":{style}{hippo}}}]}}"##
    )
}

#[test]
fn strict_check_accepts_a_small_theme() {
    let text = strict(
        r##"{"background":"#ffffff","text":"#000000ff"}"##,
        r#","hippo":{"font_family":"IBM Plex-Sans 2","font_size":14}"#,
    );
    let file = check_desktop_theme(&text).unwrap();
    let t = &file.themes()[0];
    assert_eq!(t.font_size, 14.0);
    assert_eq!(t.colors.text, Rgba(0x000000ff));
    assert!(
        !t.warnings.is_empty(),
        "missing keys fall back with warnings"
    );
}

#[test]
fn strict_check_refuses_what_the_design_lists() {
    let style = r##"{"background":"#ffffff"}"##;
    let cases: Vec<(String, &str)> = vec![
        // unknown fields at every level
        (r##"{"name":"P","author":"A","themes":[{"name":"T","appearance":"dark","style":{}}],"x":1}"##.into(), "unknown field `x`"),
        (strict(r##"{"nonsense":"#ffffff"}"##, ""), "unknown style key `nonsense`"),
        (strict(style, r#","extra":1"#), "unknown field `extra`"),
        (strict(style, r#","hippo":{"colour":1}"#), "unknown field `colour`"),
        // a duplicate key
        (strict(r##"{"text":"#ffffff","text":"#000000"}"##, ""), "duplicate style key `text`"),
        (r##"{"name":"P","name":"Q","author":"A","themes":[{"name":"T","appearance":"dark","style":{}}]}"##.into(), "duplicate field"),
        // $schema is a URL
        (r##"{"$schema":"https://zed.dev/x.json","name":"P","author":"A","themes":[{"name":"T","appearance":"dark","style":{}}]}"##.into(), "unknown field `$schema`"),
        // a background
        (strict(style, r#","hippo":{"background":{"image":"a.png"}}"#), "unknown field `background`"),
        // bad colours
        (strict(r##"{"text":"#fff"}"##, ""), "not a colour"),
        (strict(r##"{"text":"red"}"##, ""), "not a colour"),
        (strict(r##"{"text":5}"##, ""), "invalid type"),
        // font family
        (strict(style, r#","hippo":{"font_family":"a/b"}"#), "font_family"),
        (strict(style, r#","hippo":{"font_family":"a:b"}"#), "font_family"),
        (strict(style, r#","hippo":{"font_family":"https://x"}"#), "font_family"),
        (strict(style, r#","hippo":{"font_family":""}"#), "font_family"),
        (strict(style, &format!(r#","hippo":{{"font_family":"{}"}}"#, "a".repeat(65))), "font_family"),
        (strict(style, r#","hippo":{"font_size":9.9}"#), "font_size"),
        (strict(style, r#","hippo":{"font_size":24.5}"#), "font_size"),
        // appearance, shape, missing style
        (r##"{"name":"P","author":"A","themes":[{"name":"T","appearance":"sepia","style":{}}]}"##.into(), "sepia"),
        (r##"{"name":"P","author":"A","themes":[{"name":"T","appearance":"dark"}]}"##.into(), "missing field `style`"),
        (r##"{"name":"P","themes":[]}"##.into(), "missing field `author`"),
        // counts and lengths
        (r##"{"name":"P","author":"A","themes":[]}"##.into(), "1 to 16"),
        (format!(r##"{{"name":"{}","author":"A","themes":[{{"name":"T","appearance":"dark","style":{{}}}}]}}"##, "n".repeat(65)), "`name`"),
        (format!(r##"{{"name":"P","author":"{}","themes":[{{"name":"T","appearance":"dark","style":{{}}}}]}}"##, "n".repeat(129)), "`author`"),
        (format!(r##"{{"name":"P","author":"A","themes":[{{"name":"{}","appearance":"dark","style":{{}}}}]}}"##, "n".repeat(65)), "themes[0].name"),
        (r##"{"name":"P","author":"A","themes":[{"name":"","appearance":"dark","style":{}}]}"##.into(), "themes[0].name"),
        // comments and trailing commas
        (strict(style, "").replace('}', ",}"), "theme.json"),
    ];
    for (text, fault) in cases {
        let err = check_desktop_theme(&text).unwrap_err();
        assert!(err.starts_with("theme.json: "), "{err}");
        assert!(err.contains(fault), "{err} should contain {fault}\n{text}");
    }
    let seventeen: Vec<String> = (0..17)
        .map(|i| format!(r#"{{"name":"T{i}","appearance":"dark","style":{{}}}}"#))
        .collect();
    let text = format!(
        r#"{{"name":"P","author":"A","themes":[{}]}}"#,
        seventeen.join(",")
    );
    assert!(check_desktop_theme(&text).unwrap_err().contains("1 to 16"));
    // 64 and 128 characters are fine
    let text = format!(
        r#"{{"name":"{}","author":"{}","themes":[{{"name":"{}","appearance":"dark","style":{{}}}}]}}"#,
        "n".repeat(64),
        "a".repeat(128),
        "t".repeat(64)
    );
    assert!(check_desktop_theme(&text).is_ok());
}

#[test]
fn every_decoded_string_has_a_place() {
    let text = strict(
        r##"{"panel.background":"#ffffff"}"##,
        r#","hippo":{"font_family":"Mono"}"#,
    );
    let file = check_desktop_theme(&text).unwrap();
    let strings = file.decoded_strings();
    let labels: Vec<&str> = strings.iter().map(|(l, _)| l.as_str()).collect();
    assert!(labels.contains(&"theme.json: themes[0].style.panel.background"));
    assert!(labels.contains(&"theme.json: themes[0].hippo.font_family"));
    assert!(labels.contains(&"theme.json: name"));
}

#[test]
fn contrast_follows_wcag_and_the_compositing_rule() {
    let black = Rgba(0x000000ff);
    let white = Rgba(0xffffffff);
    let r = contrast(black, white, white, Appearance::Light);
    assert!((r - 21.0).abs() < 0.01, "{r}");
    assert!((contrast(white, white, white, Appearance::Light) - 1.0).abs() < 1e-6);
    // Half-transparent black over a white window is mid grey (about 3.9 to 1).
    let half = Rgba(0x00000080);
    let r = contrast(half, white, white, Appearance::Light);
    assert!(r > 3.5 && r < 4.3, "{r}");
    // A transparent window is composited over white (light) or black (dark).
    let clear = Rgba(0xffffff00);
    assert!((contrast(black, clear, clear, Appearance::Light) - 21.0).abs() < 0.01);
    assert!((contrast(white, clear, clear, Appearance::Dark) - 21.0).abs() < 0.01);
    // Order does not matter.
    assert_eq!(
        contrast(black, white, white, Appearance::Light),
        contrast(white, black, white, Appearance::Light)
    );
}

fn check_pairs(t: &Theme) {
    let c = &t.colors;
    let ap = t.appearance;
    let ratio = |a: Rgba, b: Rgba| contrast(a, b, c.window, ap);
    let name = &t.name;
    let all_surfaces = [
        ("window", c.window),
        ("dock", c.dock),
        ("centre", c.centre),
        ("title bar", c.title_bar),
        ("status bar", c.status_bar),
        ("tab bar", c.tab_bar),
        ("active tab", c.tab_active),
        ("inactive tab", c.tab_inactive),
        ("pickers", c.elevated),
        ("selected row", c.selected),
        ("hover row", c.hover),
    ];
    for (s, bg) in all_surfaces {
        for (what, fg) in [("text", c.text), ("secondary text", c.text_muted)] {
            let r = ratio(fg, bg);
            assert!(r >= 4.5, "{name}: {what} on {s} is {r}");
        }
    }
    let plain = [
        ("window", c.window),
        ("dock", c.dock),
        ("centre", c.centre),
        ("pickers", c.elevated),
    ];
    for (s, bg) in plain {
        for (what, fg) in [
            ("link", c.text_accent),
            ("error", c.error),
            ("warning", c.warning),
            ("success", c.success),
        ] {
            let r = ratio(fg, bg);
            assert!(r >= 4.5, "{name}: {what} on {s} is {r}");
        }
        for (what, fg) in [("focus", c.focus), ("scrollbar", c.scrollbar_thumb)] {
            let r = ratio(fg, bg);
            assert!(r >= 3.0, "{name}: {what} on {s} is {r}");
        }
    }
    assert!(
        ratio(c.focus, c.selected) >= 3.0,
        "{name}: focus on selected row"
    );
    assert!(
        ratio(c.deleted, c.deleted_background) >= 4.5,
        "{name}: removed"
    );
    assert!(
        ratio(c.created, c.created_background) >= 4.5,
        "{name}: added"
    );
    assert!(ratio(c.text, c.search_match) >= 4.5, "{name}: search match");
}

#[test]
fn builtin_themes_meet_aa_on_every_surface() {
    for t in builtin() {
        check_pairs(&t);
    }
}

#[test]
fn check_desktop_theme_runs_the_text_rules_on_decoded_strings() {
    // A right-to-left override written as an escape passes a check of the
    // raw bytes; it is refused once decoded, with the place of the string.
    let text =
        strict(r##"{"text":"#ffffff"}"##, "").replace(r#""name":"T""#, r#""name":"a\u202eb""#);
    assert!(!text.as_bytes().contains(&0xe2));
    let err = check_desktop_theme(&text).unwrap_err();
    assert!(err.starts_with("theme.json: themes[0].name:"), "{err}");
    assert!(err.contains("U+202E"), "{err}");
    for bad in ["\\u200b", "\\ue000"] {
        let text = strict(r##"{"text":"#ffffff"}"##, "")
            .replace(r#""author":"Someone""#, &format!(r#""author":"x{bad}y""#));
        assert!(
            check_desktop_theme(&text)
                .unwrap_err()
                .starts_with("theme.json: author"),
            "{bad}"
        );
        let text = strict(
            r##"{"text":"#ffffff"}"##,
            &format!(r#","hippo":{{"font_family":"x{bad}y"}}"#),
        );
        assert!(check_desktop_theme(&text).is_err());
    }
}
