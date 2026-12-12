# Changes

This skill, swiftui-pro, is from twostraws/SwiftUI-Agent-Skill at commit f2920b63995263f57b3e198674e89a602efba6d2, in swiftui-pro.

Changes Cyber made to the upstream files:

- `SKILL.md`: the frontmatter is rewritten to `name`, a one-line `description` and `license`. The other keys are dropped. The body is unchanged. The `metadata` block is dropped.
- `references/swift.md`, line 7: the exclamation mark of a force unwrap is in a code span with a space inside each end (two backticks each side) instead of a plain one-backtick span. Markdown renders the two the same. The plain span, followed by another code span on the same line, reads as a command line that runs when a skill loads, which a first-party loadout may not hold.
- Left out: `agents/openai.yaml` and `assets/` (an icon as PNG and SVG).
