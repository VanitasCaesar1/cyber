//! Tests of the plain text the CLI's night views and the editions share.

use super::*;

#[test]
fn plain_text_and_sentences() {
    assert_eq!(
        plain(
            "## Done\n\n- **Built** the `queue`; see [the PR](https://x.test/1).\n```\ncode\n```"
        ),
        "Done Built the queue; see the PR."
    );
    assert_eq!(
        sentences("First one. Second one is longer. Third.", 34),
        "First one. Second one is longer."
    );
    assert_eq!(sentences("one two three four", 12), "one two…");
    assert_eq!(sentences("short", 12), "short");
}
