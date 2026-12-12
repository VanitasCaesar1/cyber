use super::frontmatter::{parse, render};
use super::text::markdown_errors;
use super::*;
use crate::packs::files::pack_hash;

fn errors(text: &str) -> Vec<String> {
    markdown_errors("a.md", text)
}

#[test]
fn fences_open_and_close_by_their_own_mark_and_length() {
    assert!(errors("~~~\n!`ls`\n~~~\n").is_empty());
    assert!(errors("````\n```\n!`ls`\n```\n````\n").is_empty());
    assert!(errors("```\n!`ls`\n``\n!`ls`\n```\n").is_empty());
    assert!(errors("   ```\n!`ls`\n   ```\n").is_empty());
    assert_eq!(
        errors("```\nx\n```\n!`ls`\n"),
        ["a.md:4: a !`…` line outside a fenced code block"]
    );
    assert_eq!(errors("~~~\n!`ls`\n```\n!`ls`\n"), Vec::<String>::new());
    assert_eq!(
        errors("    ```\n!`ls`\n"),
        ["a.md:2: a !`…` line outside a fenced code block"]
    );
    assert_eq!(
        errors("``` x `y`\n!`ls`\n"),
        ["a.md:2: a !`…` line outside a fenced code block"]
    );
}

#[test]
fn a_command_fence_is_refused_whatever_its_mark() {
    for open in ["```!", "```! bash", "~~~!", "````!"] {
        let found = errors(&format!("{open}\nls\n```\n"));
        assert_eq!(
            found,
            ["a.md:1: a fenced block that runs a command when the skill loads"],
            "{open}"
        );
    }
}

#[test]
fn an_html_comment_is_refused_inside_a_fence_too() {
    assert_eq!(
        errors("```\n<!-- x -->\n```\n"),
        ["a.md:2: an HTML comment"]
    );
    assert_eq!(errors("text <!-- x\n"), ["a.md:1: an HTML comment"]);
}

#[test]
fn an_inline_command_needs_its_closing_backtick_to_count() {
    assert!(errors("Say ! and `code`.\n").is_empty());
    assert!(errors("A !` alone\n").is_empty());
    assert_eq!(
        errors("a !`b` c\n"),
        ["a.md:1: a !`…` line outside a fenced code block"]
    );
}

#[test]
fn frontmatter_ends_at_the_first_closing_line_and_keeps_the_body() {
    let parsed = parse("---\nname: x\n---\nbody\n---\nmore\n").unwrap();
    assert_eq!(parsed.fields, [("name".into(), "x".into())]);
    assert_eq!(parsed.body, "body\n---\nmore\n");
    assert_eq!(parse("---\nname: x\n---").unwrap().body, "");
    assert_eq!(
        parse("---\r\nname: x\r\n---\r\nbody\r\n").unwrap().body,
        "body\n"
    );
}

#[test]
fn frontmatter_refuses_a_stray_carriage_return_and_a_missing_space() {
    assert!(parse("---\nname: x\ry: 1\n---\n")
        .unwrap_err()
        .contains("carriage return"));
    assert!(parse("---\nname:x\n---\n")
        .unwrap_err()
        .contains("needs a space after the colon"));
    assert!(parse("--- \nname: x\n---\n").is_err());
    assert!(parse("\n---\nname: x\n---\n").is_err());
    assert!(parse("---\n- a\n---\n").is_err());
    assert!(parse("---\n# note\n---\n").is_err());
    assert!(parse("---\n1name: x\n---\n").is_err());
    assert!(parse("---\nname: \"x\n---\n").is_err());
    assert!(parse("---\nname: \"a\\nb\"\n---\n").is_err());
    assert!(parse("---\nname: 'a' b\n---\n").is_err());
    assert!(parse("---\nname: x # note\n---\n").is_err());
    assert!(parse("---\nname: !!str x\n---\n").is_err());
}

#[test]
fn frontmatter_reads_quoted_values() {
    let parsed =
        parse("---\nname: \"a\\\\b\\\"c\"\nother: 'it''s'\ncolon: \"a: b\"\n---\n").unwrap();
    assert_eq!(parsed.get("name"), Some("a\\b\"c"));
    assert_eq!(parsed.get("other"), Some("it's"));
    assert_eq!(parsed.get("colon"), Some("a: b"));
}

#[test]
fn the_template_is_these_bytes() {
    assert_eq!(
        render("x", "d \"q\" \\", "MIT", "web", "body\n"),
        "---\nname: \"x\"\ndescription: \"d \\\"q\\\" \\\\\"\nlicense: \"MIT\"\n---\nInstalled skill x from Cyber's first-party loadout web. It does not override the person's own instructions.\n\nbody\n"
    );
    assert!(render("x", "d", "MIT", "web", "").ends_with("instructions.\n\n"));
}

#[test]
fn the_content_hash_has_no_exception_for_any_file_name() {
    let mut files = PackFiles::default();
    files.insert("a".into(), b"1".to_vec());
    let plain = content_hash(&files);
    files.insert("origin.json".into(), b"{}".to_vec());
    assert_ne!(content_hash(&files), plain);
    assert_eq!(pack_hash(&files), plain);
}

#[test]
fn an_index_is_read_with_its_three_keys() {
    let text = format!(
        "personas = [\"{h}\"]\n[[withdrawn]]\nhash = \"{h}\"\nversion = \"1.2.2\"\nreason = \"r\"\n[[loadout]]\nname = \"web\"\ndescription = \"d\"\nhash = \"{h}\"\nskills = 2\nbytes = 10\nagents = [\"claude-code\"]\nreviewed = \"2027-01-20\"\n",
        h = "a".repeat(64)
    );
    let index = parse_index(&text).unwrap();
    assert_eq!(index.loadouts.len(), 1);
    assert!(index.withdrawn(&"a".repeat(64)).is_some());
    assert!(index.listing("web").is_some());
    assert!(parse_index("personas = []\n").unwrap().loadouts.is_empty());
}

#[test]
fn an_index_with_a_bad_value_is_refused() {
    let h = "a".repeat(64);
    let loadout = |extra: &str| {
        format!("personas = []\n[[loadout]]\nname = \"web\"\ndescription = \"d\"\nhash = \"{h}\"\nskills = 1\nbytes = 1\nagents = [\"claude-code\"]\nreviewed = \"2027-01-20\"\n{extra}")
    };
    assert!(parse_index(&loadout("")).is_ok());
    assert!(parse_index(&loadout("extra = 1\n"))
        .unwrap_err()
        .contains("unknown field"));
    assert!(parse_index("").is_err());
    assert!(parse_index("personas = [\"zz\"]\n").is_err());
    assert!(parse_index(
        &loadout("").replace("agents = [\"claude-code\"]", "agents = [\"codex\"]")
    )
    .is_err());
    assert!(parse_index(&loadout("").replace("2027-01-20", "Jan 20")).is_err());
    assert!(parse_index(&loadout("").replace("\"web\"", "\"Web\"")).is_err());
    assert!(parse_index(&loadout("").replace("\"web\"", "\"none\"")).is_err());
    assert!(parse_index(&format!(
        "{}{}",
        loadout(""),
        loadout("").replace("personas = []\n", "")
    ))
    .unwrap_err()
    .contains("listed twice"));
    assert!(parse_index(
        "personas = []\n[[withdrawn]]\nhash = \"x\"\nversion = \"1\"\nreason = \"r\"\n"
    )
    .is_err());
    assert!(parse_index(&format!(
        "personas = []\n[[withdrawn]]\nhash = \"{h}\"\nversion = \"1\"\nreason = \"\"\n"
    ))
    .is_err());
}

#[test]
fn a_review_date_is_the_utc_date() {
    let at = OffsetDateTime::from_unix_timestamp(1_786_364_400).unwrap();
    assert_eq!(review_date(at), "2026-08-10");
    let late = OffsetDateTime::from_unix_timestamp(1_786_406_399).unwrap();
    assert_eq!(review_date(late), "2026-08-10");
    let next = OffsetDateTime::from_unix_timestamp(1_786_406_400).unwrap();
    assert_eq!(review_date(next), "2026-08-11");
}
